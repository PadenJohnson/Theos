//! Loading the firmware's tables into a namespace, and running its methods: a reader of AML
//! (ACPI 6.5, chapter 20) that walks the bytes and does what they say as it goes.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};

use super::name::{self, Name, Path, Seg};
use super::value::*;
use super::{field, Error, Host};

/// Methods calling methods, at most.
const MAX_DEPTH: u32 = 48;
/// A `While` gives up after this many rounds, or two seconds.
const MAX_ROUNDS: u64 = 1_000_000;

/// The interpreter: the namespace and the machine it reaches.
pub struct Aml<H: Host> {
    pub host: H,
    ns: RefCell<BTreeMap<Path, Obj>>,
    /// Integers of 64 bits (tables of revision 2 and later) or 32.
    wide: Cell<bool>,
    /// Address spaces with a handler, besides memory, I/O and PCI (bit = space number).
    connected: Cell<u32>,
    depth: Cell<u32>,
    /// Tables loaded since start by the firmware's own code (Load, LoadTable).
    loaded: Cell<u32>,
}

// The interpreter is reached by one core at a time (behind the lock that holds it), and none
// of its objects ever leave it.
unsafe impl<H: Host + Send> Send for Aml<H> {}

/// Where a running method is: its scope, arguments and locals, and the names it made (gone
/// when it returns).
struct Frame {
    scope: Path,
    args: Vec<Obj>,
    locals: Vec<Obj>,
    made: Vec<Path>,
    method: bool,
    code: Rc<[u8]>,
}

impl Frame {
    fn new(scope: Path, args: Vec<Obj>, method: bool, code: Rc<[u8]>) -> Frame {
        Frame { scope, args, locals: (0..8).map(|_| obj(Value::Uninit)).collect(), made: Vec::new(), method, code }
    }
}

enum Flow {
    Next,
    Break,
    Continue,
    Return(Value),
}

/// Where a result goes.
enum Target {
    None,
    Local(usize),
    Arg(usize),
    Named(Obj, Path),
    Ref(Ref),
    Debug,
    /// What an expression gave where a name could be (`SizeOf (DerefOf (P [1]))`).
    Temp(Obj),
}

/// A place in the bytes, and where the current block ends.
struct Code<'a> {
    b: &'a [u8],
    at: usize,
    end: usize,
}

impl Code<'_> {
    fn more(&self) -> bool {
        self.at < self.end
    }
    fn peek(&self) -> Option<u8> {
        (self.at < self.end).then(|| self.b[self.at])
    }
    fn u8(&mut self) -> Result<u8, Error> {
        if self.at >= self.end {
            return Err(Error::Truncated);
        }
        self.at += 1;
        Ok(self.b[self.at - 1])
    }
    fn le(&mut self, n: usize) -> Result<u64, Error> {
        let mut v = 0u64;
        for k in 0..n {
            v |= (self.u8()? as u64) << (8 * k);
        }
        Ok(v)
    }
    /// A PkgLength's value (ACPI 20.2.4).
    fn pkg_value(&mut self) -> Result<usize, Error> {
        let lead = self.u8()?;
        let n = (lead >> 6) as usize;
        if n == 0 {
            return Ok((lead & 0x3F) as usize);
        }
        let mut len = (lead & 0x0F) as usize;
        for k in 0..n {
            len |= (self.u8()? as usize) << (4 + 8 * k);
        }
        Ok(len)
    }
    /// A PkgLength, as where its block ends (cut at the enclosing block's end: some tables'
    /// lengths run past it).
    fn pkg(&mut self) -> Result<usize, Error> {
        let start = self.at;
        let len = self.pkg_value()?;
        Ok((start + len).min(self.end).max(self.at))
    }
    fn name(&mut self) -> Result<Name, Error> {
        name::read(&self.b[..self.end], &mut self.at)
    }
    fn sub(&self, end: usize) -> Code<'_> {
        Code { b: self.b, at: self.at, end }
    }
}

fn int(v: u64) -> Value {
    Value::Integer(v)
}

impl<H: Host> Aml<H> {
    /// A namespace with what the interpreter itself provides: the root scopes, `\_GL`,
    /// `\_OS`, `\_OSI` and `\_REV` (as Windows answers, as Linux and ACPICA do).
    pub fn new(host: H, dsdt_revision: u8) -> Aml<H> {
        let a = Aml { host, ns: RefCell::new(BTreeMap::new()), wide: Cell::new(dsdt_revision >= 2), connected: Cell::new(0), depth: Cell::new(0), loaded: Cell::new(0) };
        {
            let mut ns = a.ns.borrow_mut();
            ns.insert(Vec::new(), obj(Value::Scope));
            for s in [b"_GPE", b"_PR_", b"_SB_", b"_SI_", b"_TZ_"] {
                ns.insert(vec![*s], obj(Value::Scope));
            }
            ns.insert(vec![*b"_GL_"], obj(Value::Mutex));
            ns.insert(vec![*b"_OS_"], obj(Value::String(b"Microsoft Windows NT".to_vec())));
            ns.insert(vec![*b"_OSI"], obj(Value::Native(0)));
            ns.insert(vec![*b"_REV"], obj(Value::Integer(2)));
        }
        a
    }

    pub fn wide(&self) -> bool {
        self.wide.get()
    }

    fn ones(&self) -> u64 {
        cut(u64::MAX, self.wide.get())
    }

    /// Tell the interpreter an address space has a handler now (the embedded controller's,
    /// once Theos can reach it).
    pub fn connect(&self, space: u8) {
        self.connected.set(self.connected.get() | 1 << space);
    }

    pub fn connected(&self, space: u8) -> bool {
        space < 32 && self.connected.get() & (1 << space) != 0
    }

    // ---- the namespace --------------------------------------------------------------------

    /// The object at a path.
    pub fn get(&self, path: &Name) -> Option<Obj> {
        self.ns.borrow().get(&path.segs).cloned()
    }

    /// Where a name written in `scope` is, by the search rules (a package's names may have
    /// been written before what they name was defined): its path, if it's there.
    pub fn lookup(&self, name: &Name, scope: &Name) -> Option<Name> {
        self.find(name, &scope.segs).map(|(p, _)| Name::path(&p))
    }

    /// Every device, processor, thermal zone and power resource, in order (a parent before
    /// what's inside it).
    pub fn devices(&self) -> Vec<(Name, &'static str)> {
        self.ns
            .borrow()
            .iter()
            .filter_map(|(p, o)| match &*o.borrow() {
                Value::Device => Some((Name::path(p), "device")),
                Value::Processor => Some((Name::path(p), "processor")),
                Value::ThermalZone => Some((Name::path(p), "thermal zone")),
                Value::PowerResource => Some((Name::path(p), "power resource")),
                _ => None,
            })
            .collect()
    }

    /// Where `name` is from `scope`: a single segment is searched for in the scope and then
    /// each one around it (ACPI 5.3).
    fn find(&self, name: &Name, scope: &[Seg]) -> Option<(Path, Obj)> {
        let ns = self.ns.borrow();
        if name.searched() {
            let mut s = scope.to_vec();
            loop {
                s.push(name.segs[0]);
                if let Some(o) = ns.get(&s) {
                    return Some((s, o.clone()));
                }
                s.pop();
                if s.pop().is_none() {
                    return None;
                }
            }
        }
        let p = name.resolve(&Name::path(scope)).ok()?.segs;
        let o = ns.get(&p)?.clone();
        Some((p, o))
    }

    fn define(&self, f: &mut Frame, name: &Name, v: Value) -> Result<Obj, Error> {
        let p = name.resolve(&Name::path(&f.scope))?.segs;
        if p.is_empty() {
            return Err(Error::BadName);
        }
        let mut ns = self.ns.borrow_mut();
        if let Some(o) = ns.get(&p) {
            // Defined twice (two tables, or a name a table declared as External): the first
            // stays, unless it was only a placeholder.
            if matches!(&*o.borrow(), Value::Uninit | Value::Name(_)) {
                *o.borrow_mut() = v;
            } else if !matches!(v, Value::Scope) {
                self.host.say(format_args!("{} is defined twice; the first is kept", Name::path(&p)));
            }
            return Ok(o.clone());
        }
        let o = obj(v);
        ns.insert(p.clone(), o.clone());
        if f.method {
            f.made.push(p);
        }
        Ok(o)
    }

    // ---- loading and running --------------------------------------------------------------

    /// Load a table's AML (the bytes after its 36-byte header): its definitions go into the
    /// namespace, and its top-level code runs.
    pub fn load_table(&self, aml: &[u8]) -> Result<(), Error> {
        self.depth.set(0);
        self.load_code(aml)
    }

    /// (Also from inside a running method: Load.)
    fn load_code(&self, aml: &[u8]) -> Result<(), Error> {
        let code: Rc<[u8]> = Rc::from(aml);
        let mut f = Frame::new(Vec::new(), Vec::new(), false, code.clone());
        let mut c = Code { b: &code, at: 0, end: code.len() };
        self.terms(&mut c, &mut f).map(|_| ())
    }

    /// How many tables the firmware's own code has loaded since start.
    #[allow(dead_code)] // (PCs only, in the kernel)
    pub fn loaded(&self) -> u32 {
        self.loaded.get()
    }

    /// A whole table (header and all) the firmware's code asked to load: checked (its kind,
    /// its length, its check sum), then loaded as the tables at start are.
    fn load_bytes(&self, t: &[u8]) -> Result<(), Error> {
        let len = t.get(4..8).map_or(0, |l| u32::from_le_bytes([l[0], l[1], l[2], l[3]]) as usize);
        if !(36..=t.len()).contains(&len) || !(t.starts_with(b"SSDT") || t.starts_with(b"PSDT") || t.starts_with(b"OEM")) {
            return Err(Error::Host(String::from("not a table of AML")));
        }
        if t[..len].iter().fold(0u8, |a, &b| a.wrapping_add(b)) != 0 {
            return Err(Error::Host(String::from("a table whose check sum is wrong")));
        }
        self.loaded.set(self.loaded.get() + 1);
        let name: Vec<u8> = t[16..24].iter().copied().take_while(|&c| c != 0).collect();
        self.host.say(format_args!("the firmware loaded its table {:?}", text(&name).trim_end()));
        self.load_code(&t[36..len])
    }

    /// Run a method (or read a value) at a path, with these arguments. None if there's
    /// nothing there.
    pub fn eval(&self, path: &Name, args: Vec<Value>) -> Result<Option<Value>, Error> {
        self.depth.set(0);
        self.value_at(&path.segs, args)
    }

    /// The same from inside a running method (a region's device's `_ADR`).
    pub(super) fn value_at(&self, path: &[Seg], args: Vec<Value>) -> Result<Option<Value>, Error> {
        let Some(o) = self.ns.borrow().get(path).cloned() else { return Ok(None) };
        let v = o.borrow().clone();
        Ok(Some(match v {
            Value::Method(m) => self.call(&m, args.into_iter().map(obj).collect())?,
            Value::Native(n) => self.native(n, &args)?,
            _ => self.read(&o)?,
        }))
    }

    /// Store into an object as Store does (an index field's index, a bank's number).
    pub(super) fn store_into(&self, o: &Obj, v: Value) -> Result<(), Error> {
        self.store_named(v, o)
    }

    /// Start the namespace as ACPICA does: `\_INI`, `\_SB._INI`, then each device's `_STA`
    /// and, if it's there and working, its `_INI` (and not those of what's inside one that
    /// isn't).
    pub fn initialize(&self) {
        for p in ["\\_INI", "\\_SB._INI"] {
            if let Err(e) = self.eval(&Name::from_str(p).unwrap_or_default(), Vec::new()) {
                self.host.say(format_args!("{} failed: {:?}", p, e));
            }
        }
        let mut skip: Vec<Path> = Vec::new();
        for (dev, _) in self.devices() {
            if skip.iter().any(|s| dev.segs.starts_with(s)) {
                continue;
            }
            let mut sta = dev.segs.clone();
            sta.push(*b"_STA");
            let on = match self.eval(&Name::path(&sta), Vec::new()) {
                Ok(Some(Value::Integer(s))) => s & 1 != 0 && s & 8 != 0,
                Ok(_) => true,
                Err(e) => {
                    self.host.say(format_args!("{}._STA failed: {:?}", dev, e));
                    false
                }
            };
            if !on {
                skip.push(dev.segs.clone());
                continue;
            }
            let mut ini = dev.segs.clone();
            ini.push(*b"_INI");
            if let Err(e) = self.eval(&Name::path(&ini), Vec::new()) {
                self.host.say(format_args!("{}._INI failed: {:?}", dev, e));
            }
        }
    }

    /// Run a method. Its arguments are objects: a package, buffer or string passed by name is
    /// the caller's own (what the method changes in it, the caller sees), as in ACPICA.
    fn call(&self, m: &Method, args: Vec<Obj>) -> Result<Value, Error> {
        if self.depth.get() >= MAX_DEPTH {
            return Err(Error::TooDeep);
        }
        self.depth.set(self.depth.get() + 1);
        let code = m.code.clone();
        let mut args = args;
        while args.len() < 7 {
            args.push(obj(Value::Uninit));
        }
        let mut f = Frame::new(m.path.clone(), args, true, code.clone());
        let mut c = Code { b: &code, at: m.start, end: m.end };
        let r = self.terms(&mut c, &mut f);
        // The names it made go with it.
        if !f.made.is_empty() {
            let mut ns = self.ns.borrow_mut();
            for p in &f.made {
                ns.remove(p);
            }
        }
        self.depth.set(self.depth.get() - 1);
        Ok(match r? {
            Flow::Return(v) => v,
            // (A method that ends without Return gives nothing: zero, as Windows does.)
            _ => int(0),
        })
    }

    fn native(&self, which: u8, args: &[Value]) -> Result<Value, Error> {
        match which {
            // \_OSI: what Windows says it is.
            _ => {
                let Some(Value::String(s)) = args.first() else { return Err(Error::Type("a string", "something else")) };
                let yes = match &s[..] {
                    b"Windows 2000" | b"Windows 2001" | b"Windows 2001 SP1" | b"Windows 2001 SP2" | b"Windows 2001.1"
                    | b"Windows 2001.1 SP1" | b"Windows 2006" | b"Windows 2006 SP1" | b"Windows 2006 SP2"
                    | b"Windows 2006.1" | b"Windows 2009" | b"Windows 2012" | b"Windows 2013" | b"Windows 2015"
                    | b"Windows 2016" | b"Windows 2017" | b"Windows 2017.2" | b"Windows 2018" | b"Windows 2018.2"
                    | b"Windows 2019" | b"Windows 2020" | b"Windows 2021" | b"Windows 2022" => true,
                    b"Extended Address Space Descriptor" | b"Module Device" | b"3.0 Thermal Model"
                    | b"3.0 _SCP Extensions" | b"Processor Aggregator Device" => true,
                    b"Linux" => {
                        self.host.say(format_args!("the firmware asked _OSI(\"Linux\"); answered no, as Windows does"));
                        false
                    }
                    _ => false,
                };
                Ok(int(if yes { self.ones() } else { 0 }))
            }
        }
    }

    fn terms(&self, c: &mut Code, f: &mut Frame) -> Result<Flow, Error> {
        while c.more() {
            let start = c.at;
            match self.term(c, f) {
                Ok(Flow::Next) => {}
                Ok(flow) => return Ok(flow),
                Err(e) if !f.method => {
                    // Loading: a definition that fails is skipped where its end is known,
                    // and loading goes on.
                    let mut k = c.sub(c.end);
                    k.at = start;
                    match skip_end(&mut k) {
                        Some(end) => {
                            self.host.say(format_args!("a definition at {:#x} was skipped: {:?}", start, e));
                            c.at = end;
                        }
                        None => return Err(e),
                    }
                }
                Err(e) => return Err(e),
            }
        }
        Ok(Flow::Next)
    }

    /// A block's body in its own scope.
    fn body(&self, c: &mut Code, f: &mut Frame, scope: Path, end: usize) -> Result<(), Error> {
        let old = core::mem::replace(&mut f.scope, scope);
        let mut sub = c.sub(end);
        let r = self.terms(&mut sub, f);
        f.scope = old;
        c.at = end;
        match r {
            Ok(_) => Ok(()),
            Err(e) if !f.method => {
                self.host.say(format_args!("the rest of a block was skipped: {:?}", e));
                Ok(())
            }
            Err(e) => Err(e),
        }
    }

    /// One statement (ACPI 20.2.5).
    fn term(&self, c: &mut Code, f: &mut Frame) -> Result<Flow, Error> {
        let start = c.at;
        let op = c.u8()?;
        match op {
            0x10 => {
                // Scope
                let end = c.pkg()?;
                let n = c.name()?;
                let p = n.resolve(&Name::path(&f.scope))?.segs;
                if !self.ns.borrow().contains_key(&p) {
                    self.ns.borrow_mut().insert(p.clone(), obj(Value::Scope));
                }
                self.body(c, f, p, end)?;
            }
            0x08 => {
                // Name
                let n = c.name()?;
                let v = self.arg(c, f)?;
                self.define(f, &n, v)?;
            }
            0x06 => {
                // Alias: the source may be in a scope around (searched), and may be missing.
                let src = c.name()?;
                let alias = c.name()?;
                match self.find(&src, &f.scope) {
                    Some((_, o)) => {
                        let p = alias.resolve(&Name::path(&f.scope))?.segs;
                        self.ns.borrow_mut().entry(p).or_insert(o);
                    }
                    None => self.host.say(format_args!("Alias of {} that isn't there: skipped", src)),
                }
            }
            0x14 => {
                // Method
                let end = c.pkg()?;
                let n = c.name()?;
                let flags = c.u8()?;
                let path = n.resolve(&Name::path(&f.scope))?.segs;
                // (Serialized or not makes no difference: one core runs this code, a method at a time.)
                let m = Method { args: flags & 7, code: f.code.clone(), start: c.at, end, path };
                c.at = end;
                self.define(f, &n, Value::Method(Rc::new(m)))?;
            }
            0x15 => {
                // External: only says what another table has.
                c.name()?;
                c.u8()?;
                c.u8()?;
            }
            0xA0 => return self.if_else(c, f),
            0xA2 => return self.while_loop(c, f),
            0xA3 | 0xCC => {} // Noop, BreakPoint
            0xA4 => {
                let v = if c.more() { self.arg(c, f)? } else { int(0) };
                return Ok(Flow::Return(v));
            }
            0xA5 => return Ok(Flow::Break),
            0x9F => return Ok(Flow::Continue),
            0x86 => {
                // Notify
                let t = self.super_name(c, f)?;
                let v = self.int_arg(c, f)?;
                let path = match &t {
                    Target::Named(_, p) => Some(p.clone()),
                    _ => None,
                };
                if let Some(p) = path {
                    self.host.notify(&Name::path(&p), v);
                }
            }
            0x8A | 0x8B | 0x8C | 0x8D | 0x8F => {
                // CreateDWordField, CreateWordField, CreateByteField, CreateBitField,
                // CreateQWordField
                let src = self.obj_arg(c, f)?;
                let at = self.int_arg(c, f)? as usize;
                let n = c.name()?;
                let (bit, bits) = match op {
                    0x8A => (at * 8, 32),
                    0x8B => (at * 8, 16),
                    0x8C => (at * 8, 8),
                    0x8D => (at, 1),
                    _ => (at * 8, 64),
                };
                self.buffer_field(f, src, bit, bits, &n)?;
            }
            0x5B => return self.ext_term(c, f, start),
            _ => {
                // An expression for what it does (a method called, a Store).
                c.at = start;
                self.arg(c, f)?;
            }
        }
        Ok(Flow::Next)
    }

    fn buffer_field(&self, f: &mut Frame, src: Obj, bit: usize, bits: usize, n: &Name) -> Result<(), Error> {
        let len = match &*src.borrow() {
            Value::Buffer(b) => b.len() * 8,
            v => return Err(Error::Type("a buffer", kind(v))),
        };
        if bit + bits > len {
            return Err(Error::Index);
        }
        self.define(f, n, Value::BufferField { buf: src, bit, bits })?;
        Ok(())
    }

    fn ext_term(&self, c: &mut Code, f: &mut Frame, start: usize) -> Result<Flow, Error> {
        let op = c.u8()?;
        match op {
            0x01 => {
                // Mutex
                let n = c.name()?;
                c.u8()?;
                self.define(f, &n, Value::Mutex)?;
            }
            0x02 => {
                let n = c.name()?;
                self.define(f, &n, Value::Event(Rc::new(Cell::new(0))))?;
            }
            0x13 => {
                // CreateField
                let src = self.obj_arg(c, f)?;
                let bit = self.int_arg(c, f)? as usize;
                let bits = self.int_arg(c, f)? as usize;
                let n = c.name()?;
                self.buffer_field(f, src, bit, bits, &n)?;
            }
            0x20 => {
                // Load: a table the firmware keeps in memory for when it's wanted (a laptop's
                // idle states, once it knows what the system handles), from an operation
                // region or a buffer.
                let n = c.name()?;
                let t = self.target(c, f)?;
                let (_, o) = self.find(&n, &f.scope).ok_or(Error::NotFound(n.as_string()))?;
                let v = o.borrow().clone();
                let bytes = match v {
                    Value::Region(r) if r.space == 0 => {
                        self.host.table(r.base, r.len as usize).ok_or(Error::Host(String::from("the table isn't in memory")))?
                    }
                    Value::Buffer(b) => b,
                    Value::Field(_) | Value::BufferField { .. } => to_buf(&self.read(&o)?, true)?,
                    v => return Err(Error::Type("a region or buffer holding a table", kind(&v))),
                };
                self.load_bytes(&bytes)?;
                self.store(int(self.loaded.get() as u64), &t, f)?;
            }
            0x2A => {
                // Unload: what a table defined stays (nothing here frees it).
                self.super_name(c, f)?;
            }
            0x21 => {
                let us = self.int_arg(c, f)?;
                self.host.stall(us.min(1000));
            }
            0x22 => {
                let ms = self.int_arg(c, f)?;
                self.host.sleep(ms.min(2000));
            }
            0x24 => {
                // Signal
                if let Some(Value::Event(e)) = self.target_value(c, f)? {
                    e.set(e.get().saturating_add(1));
                }
            }
            0x26 => {
                // Reset
                if let Some(Value::Event(e)) = self.target_value(c, f)? {
                    e.set(0);
                }
            }
            0x27 => {
                // Release: one core runs this code, one method at a time; mutexes are free.
                self.super_name(c, f)?;
            }
            0x32 => {
                // Fatal
                let kind = c.u8()?;
                let code = c.le(4)?;
                let arg = self.int_arg(c, f)?;
                return Err(Error::Fatal(kind, code as u32, arg));
            }
            0x80 => {
                // OperationRegion
                let n = c.name()?;
                let space = c.u8()?;
                let base = self.int_arg(c, f)?;
                let len = self.int_arg(c, f)?;
                let r = Region { space, base, len, scope: f.scope.clone(), pci: Cell::new(None) };
                self.define(f, &n, Value::Region(Rc::new(r)))?;
            }
            0x81 | 0x86 | 0x87 => self.fields(c, f, op)?,
            0x82 | 0x83 | 0x84 | 0x85 => {
                // Device, Processor, PowerResource, ThermalZone
                let end = c.pkg()?;
                let n = c.name()?;
                let v = match op {
                    0x82 => Value::Device,
                    0x83 => {
                        c.u8()?;
                        c.le(4)?;
                        c.u8()?;
                        Value::Processor
                    }
                    0x84 => {
                        c.u8()?;
                        c.le(2)?;
                        Value::PowerResource
                    }
                    _ => Value::ThermalZone,
                };
                self.define(f, &n, v)?;
                let p = n.resolve(&Name::path(&f.scope))?.segs;
                self.body(c, f, p, end)?;
            }
            0x88 => {
                // DataRegion: a table as a region; not read.
                let n = c.name()?;
                for _ in 0..3 {
                    self.arg(c, f)?;
                }
                let r = Region { space: 0xFE, base: 0, len: 0, scope: f.scope.clone(), pci: Cell::new(None) };
                self.define(f, &n, Value::Region(Rc::new(r)))?;
            }
            _ => {
                c.at = start;
                self.arg(c, f)?;
            }
        }
        Ok(Flow::Next)
    }

    fn if_else(&self, c: &mut Code, f: &mut Frame) -> Result<Flow, Error> {
        let end = c.pkg()?;
        let mut sub = c.sub(end);
        let yes = self.int_arg(&mut sub, f)? != 0;
        let body = sub.at;
        c.at = end;
        let else_end = if c.peek() == Some(0xA1) {
            c.u8()?;
            Some((c.at, c.pkg()?))
        } else {
            None
        };
        let flow = if yes {
            let mut b = Code { b: c.b, at: body, end };
            self.terms(&mut b, f)?
        } else if let Some((_, ee)) = else_end {
            let mut b = Code { b: c.b, at: c.at, end: ee };
            self.terms(&mut b, f)?
        } else {
            Flow::Next
        };
        if let Some((_, ee)) = else_end {
            c.at = ee;
        }
        Ok(flow)
    }

    fn while_loop(&self, c: &mut Code, f: &mut Frame) -> Result<Flow, Error> {
        let end = c.pkg()?;
        let top = c.at;
        let t0 = self.host.nanos();
        let mut rounds = 0u64;
        loop {
            let mut sub = Code { b: c.b, at: top, end };
            if self.int_arg(&mut sub, f)? == 0 {
                break;
            }
            match self.terms(&mut sub, f)? {
                Flow::Break => break,
                Flow::Return(v) => {
                    c.at = end;
                    return Ok(Flow::Return(v));
                }
                _ => {}
            }
            rounds += 1;
            if rounds >= MAX_ROUNDS || (rounds % 1024 == 0 && self.host.nanos().wrapping_sub(t0) > 2_000_000_000) {
                return Err(Error::TooLong);
            }
        }
        c.at = end;
        Ok(Flow::Next)
    }

    /// Field, IndexField, BankField and their lists of fields (ACPI 19.6.48).
    fn fields(&self, c: &mut Code, f: &mut Frame, op: u8) -> Result<(), Error> {
        let end = c.pkg()?;
        let mut sub = c.sub(end);
        let first = sub.name()?;
        let (holder, flags) = match op {
            0x81 => {
                let (_, r) = self.find(&first, &f.scope).ok_or(Error::NotFound(first.as_string()))?;
                (Holder::Region(r), sub.u8()?)
            }
            0x86 => {
                let data = sub.name()?;
                let (_, index) = self.find(&first, &f.scope).ok_or(Error::NotFound(first.as_string()))?;
                let (_, data) = self.find(&data, &f.scope).ok_or(Error::NotFound(data.as_string()))?;
                (Holder::Index { index, data }, sub.u8()?)
            }
            _ => {
                let bank = sub.name()?;
                let value = self.int_arg(&mut sub, f)?;
                let (_, region) = self.find(&first, &f.scope).ok_or(Error::NotFound(first.as_string()))?;
                let (_, bank) = self.find(&bank, &f.scope).ok_or(Error::NotFound(bank.as_string()))?;
                (Holder::Bank { region, bank, value }, sub.u8()?)
            }
        };
        let region_len = match &holder {
            Holder::Region(r) | Holder::Bank { region: r, .. } => match &*r.borrow() {
                Value::Region(r) => r.len,
                _ => u64::MAX,
            },
            Holder::Index { .. } => u64::MAX,
        };
        let holder = Rc::new(holder);
        let mut access = flags & 0x0F;
        let update = (flags >> 5) & 3;
        let mut bit = 0usize;
        while sub.more() {
            match sub.peek() {
                Some(0x00) => {
                    sub.u8()?;
                    bit += sub.pkg_value()?;
                }
                Some(0x01) => {
                    sub.u8()?;
                    access = sub.u8()? & 0x0F;
                    sub.u8()?;
                }
                Some(0x03) => {
                    sub.u8()?;
                    access = sub.u8()? & 0x0F;
                    sub.u8()?;
                    sub.u8()?;
                }
                Some(0x02) => {
                    // Connection (GPIO, serial buses): not used.
                    sub.u8()?;
                    if sub.peek() == Some(0x11) {
                        sub.u8()?;
                        let e = sub.pkg()?;
                        sub.at = e;
                    } else {
                        sub.name()?;
                    }
                }
                _ => {
                    let s = sub.b.get(sub.at..sub.at + 4).ok_or(Error::Truncated)?;
                    let n = Name { root: false, up: 0, segs: vec![[s[0], s[1], s[2], s[3]]] };
                    sub.at += 4;
                    let bits = sub.pkg_value()?;
                    let width = field::width(access, bit, bits, region_len);
                    let fl = Field { holder: share(&holder), bit, bits, width, update };
                    self.define(f, &n, Value::Field(Rc::new(fl)))?;
                    bit += bits;
                }
            }
        }
        c.at = end;
        Ok(())
    }

    // ---- values ---------------------------------------------------------------------------

    /// An object's value: a field or buffer field read, a package copied.
    pub fn read(&self, o: &Obj) -> Result<Value, Error> {
        let v = o.borrow().clone();
        Ok(match v {
            Value::Field(fl) => field::read(self, &fl)?,
            Value::BufferField { buf, bit, bits } => {
                let b = match &*buf.borrow() {
                    Value::Buffer(b) => b.clone(),
                    v => return Err(Error::Type("a buffer", kind(v))),
                };
                let out = field::get_bits(&b, bit, bits);
                if bits <= if self.wide.get() { 64 } else { 32 } {
                    int(out.iter().take(8).rev().fold(0u64, |a, &x| a << 8 | x as u64))
                } else {
                    Value::Buffer(out)
                }
            }
            Value::Package(_) => deep(&v),
            other => other,
        })
    }

    fn int_arg(&self, c: &mut Code, f: &mut Frame) -> Result<u64, Error> {
        let v = self.arg(c, f)?;
        let v = self.through(v)?;
        to_int(&v, self.wide.get())
    }

    /// A reference followed to what it refers to (for operands that want a value).
    fn through(&self, v: Value) -> Result<Value, Error> {
        match v {
            Value::Ref(r) => self.deref(&r),
            other => Ok(other),
        }
    }

    fn deref(&self, r: &Ref) -> Result<Value, Error> {
        match r {
            Ref::Named(o) | Ref::Elem(o) => self.read(o),
            Ref::Byte(o, i) => match &*o.borrow() {
                Value::Buffer(b) | Value::String(b) => Ok(int(*b.get(*i).ok_or(Error::Index)? as u64)),
                v => Err(Error::Type("a buffer", kind(v))),
            },
        }
    }

    /// A term's value (ACPI 20.2.5.4, TermArg).
    fn arg(&self, c: &mut Code, f: &mut Frame) -> Result<Value, Error> {
        let start = c.at;
        let op = c.u8()?;
        let w = self.wide.get();
        Ok(match op {
            0x00 => int(0),
            0x01 => int(1),
            0xFF => int(self.ones()),
            0x0A => int(c.le(1)?),
            0x0B => int(c.le(2)?),
            0x0C => int(c.le(4)?),
            0x0E => int(cut(c.le(8)?, w)),
            0x0D => {
                let s = c.at;
                while c.u8()? != 0 {}
                Value::String(c.b[s..c.at - 1].to_vec())
            }
            0x11 => {
                let end = c.pkg()?;
                let mut sub = c.sub(end);
                let size = self.int_arg(&mut sub, f)? as usize;
                let mut b = vec![0u8; size.min(1 << 20)];
                let init = &c.b[sub.at..end];
                let n = init.len().min(b.len());
                b[..n].copy_from_slice(&init[..n]);
                c.at = end;
                Value::Buffer(b)
            }
            0x12 | 0x13 => {
                let end = c.pkg()?;
                let mut sub = c.sub(end);
                let n = if op == 0x12 { sub.u8()? as usize } else { self.int_arg(&mut sub, f)? as usize };
                let mut items = Vec::new();
                while sub.more() {
                    items.push(obj(self.element(&mut sub, f)?));
                }
                // (More given than declared is allowed; fewer are left uninitialized.)
                while items.len() < n.min(4096) {
                    items.push(obj(Value::Uninit));
                }
                c.at = end;
                Value::Package(items)
            }
            0x60..=0x67 => {
                let v = f.locals[(op - 0x60) as usize].borrow().clone();
                deep(&v)
            }
            0x68..=0x6E => {
                let v = f.args[(op - 0x68) as usize].borrow().clone();
                match v {
                    // (An argument that refers to an object is read through.)
                    Value::Ref(r) => self.deref(&r)?,
                    other => deep(&other),
                }
            }
            0x5B => return self.ext_arg(c, f, start),
            0x70 => {
                let v = self.arg(c, f)?;
                let v = self.through(v)?;
                let t = self.super_name(c, f)?;
                self.store(v.clone(), &t, f)?;
                v
            }
            0x71 => {
                let t = self.super_name(c, f)?;
                Value::Ref(self.reference(t, f)?)
            }
            0x72 | 0x74 | 0x77 | 0x79 | 0x7A | 0x7B | 0x7C | 0x7D | 0x7E | 0x7F | 0x85 => {
                let a = self.int_arg(c, f)?;
                let b = self.int_arg(c, f)?;
                let r = match op {
                    0x72 => a.wrapping_add(b),
                    0x74 => a.wrapping_sub(b),
                    0x77 => a.wrapping_mul(b),
                    0x79 => {
                        if b >= 64 {
                            0
                        } else {
                            a << b
                        }
                    }
                    0x7A => {
                        if b >= 64 {
                            0
                        } else {
                            a >> b
                        }
                    }
                    0x7B => a & b,
                    0x7C => !(a & b),
                    0x7D => a | b,
                    0x7E => !(a | b),
                    0x7F => a ^ b,
                    _ => {
                        if b == 0 {
                            return Err(Error::DivideByZero);
                        }
                        a % b
                    }
                };
                let r = int(cut(r, w));
                let t = self.target(c, f)?;
                self.store(r.clone(), &t, f)?;
                r
            }
            0x75 | 0x76 => {
                let t = self.super_name(c, f)?;
                let v = to_int(&self.target_read(&t, f)?, w)?;
                let r = int(cut(if op == 0x75 { v.wrapping_add(1) } else { v.wrapping_sub(1) }, w));
                self.store(r.clone(), &t, f)?;
                r
            }
            0x78 => {
                let a = self.int_arg(c, f)?;
                let b = self.int_arg(c, f)?;
                if b == 0 {
                    return Err(Error::DivideByZero);
                }
                let rem = self.target(c, f)?;
                let quo = self.target(c, f)?;
                self.store(int(a % b), &rem, f)?;
                self.store(int(a / b), &quo, f)?;
                int(a / b)
            }
            0x80 | 0x81 | 0x82 => {
                let a = self.int_arg(c, f)?;
                let r = match op {
                    0x80 => cut(!a, w),
                    0x81 => {
                        if a == 0 {
                            0
                        } else {
                            64 - a.leading_zeros() as u64
                        }
                    }
                    _ => {
                        if a == 0 {
                            0
                        } else {
                            a.trailing_zeros() as u64 + 1
                        }
                    }
                };
                let t = self.target(c, f)?;
                self.store(int(r), &t, f)?;
                int(r)
            }
            0x83 => {
                let v = self.arg(c, f)?;
                match v {
                    Value::Ref(r) => self.deref(&r)?,
                    Value::String(s) => {
                        // A name as a string.
                        let n = Name::from_str(&text(&s))?;
                        let (_, o) = self.find(&n, &f.scope).ok_or(Error::NotFound(text(&s)))?;
                        self.read(&o)?
                    }
                    other => other,
                }
            }
            0x87 => {
                let t = self.super_name(c, f)?;
                let v = self.target_read(&t, f)?;
                let v = self.through(v)?;
                int(match &v {
                    Value::String(s) | Value::Buffer(s) => s.len() as u64,
                    Value::Package(p) => p.len() as u64,
                    v => return Err(Error::Type("a string, buffer or package", kind(v))),
                })
            }
            0x88 => {
                let src = self.obj_arg(c, f)?;
                let i = self.int_arg(c, f)? as usize;
                let r = {
                    let v = src.borrow();
                    match &*v {
                        Value::Package(p) => Ref::Elem(p.get(i).ok_or(Error::Index)?.clone()),
                        Value::Buffer(b) | Value::String(b) => {
                            if i >= b.len() {
                                return Err(Error::Index);
                            }
                            Ref::Byte(src.clone(), i)
                        }
                        v => return Err(Error::Type("a package, buffer or string", kind(v))),
                    }
                };
                let t = self.target(c, f)?;
                self.store(Value::Ref(r.clone()), &t, f)?;
                Value::Ref(r)
            }
            0x89 => {
                let p = self.arg(c, f)?;
                let p = self.through(p)?;
                let op1 = c.u8()?;
                let v1 = self.int_arg(c, f)?;
                let op2 = c.u8()?;
                let v2 = self.int_arg(c, f)?;
                let start = self.int_arg(c, f)? as usize;
                let Value::Package(items) = p else { return Err(Error::Type("a package", kind(&p))) };
                let test = |op: u8, x: u64, v: u64| match op {
                    0 => true,
                    1 => x == v,
                    2 => x <= v,
                    3 => x < v,
                    4 => x >= v,
                    5 => x > v,
                    _ => false,
                };
                let mut found = self.ones();
                for (k, e) in items.iter().enumerate().skip(start) {
                    let Ok(x) = to_int(&e.borrow(), w) else { continue };
                    if test(op1, x, v1) && test(op2, x, v2) {
                        found = k as u64;
                        break;
                    }
                }
                int(found)
            }
            0x8E => {
                let t = self.super_name(c, f)?;
                let v = match &t {
                    Target::Named(o, _) => o.borrow().clone(),
                    _ => self.target_read(&t, f)?,
                };
                let v = match v {
                    Value::Ref(Ref::Named(o)) | Value::Ref(Ref::Elem(o)) => o.borrow().clone(),
                    other => other,
                };
                int(type_number(&v))
            }
            0x90 | 0x91 => {
                let a = self.int_arg(c, f)? != 0;
                let b = self.int_arg(c, f)? != 0;
                self.truth(if op == 0x90 { a && b } else { a || b })
            }
            0x92 => match c.peek() {
                Some(0x93) | Some(0x94) | Some(0x95) => {
                    let o = c.u8()?;
                    let r = self.compare(c, f, o)?;
                    self.truth(!r)
                }
                _ => {
                    let a = self.int_arg(c, f)?;
                    self.truth(a == 0)
                }
            },
            0x93 | 0x94 | 0x95 => {
                let r = self.compare(c, f, op)?;
                self.truth(r)
            }
            0x73 | 0x84 => {
                let a = self.arg(c, f)?;
                let a = self.through(a)?;
                let b = self.arg(c, f)?;
                let b = self.through(b)?;
                let r = if op == 0x84 {
                    // ConcatenateResTemplate: the first's end tag dropped.
                    let mut x = to_buf(&a, w)?;
                    if x.len() >= 2 && x[x.len() - 2] == 0x79 {
                        x.truncate(x.len() - 2);
                    }
                    x.extend_from_slice(&to_buf(&b, w)?);
                    Value::Buffer(x)
                } else {
                    match &a {
                        Value::Integer(_) => {
                            let mut x = to_buf(&a, w)?;
                            x.extend_from_slice(&to_buf(&int(to_int(&b, w)?), w)?);
                            Value::Buffer(x)
                        }
                        Value::String(s) => {
                            let mut x = s.clone();
                            x.extend_from_slice(&to_str(&b, w)?);
                            Value::String(x)
                        }
                        Value::Buffer(s) => {
                            let mut x = s.clone();
                            x.extend_from_slice(&to_buf(&b, w)?);
                            Value::Buffer(x)
                        }
                        v => {
                            // (Other objects concatenate as their names, in ACPI 6.)
                            let mut x = format!("[{}]", kind(v)).into_bytes();
                            x.extend_from_slice(&to_str(&b, w).unwrap_or_default());
                            Value::String(x)
                        }
                    }
                };
                let t = self.target(c, f)?;
                self.store(r.clone(), &t, f)?;
                r
            }
            0x96 | 0x97 | 0x98 | 0x99 => {
                let a = self.arg(c, f)?;
                let a = self.through(a)?;
                let r = match op {
                    0x96 => Value::Buffer(to_buf(&a, w)?),
                    0x97 => Value::String(match &a {
                        Value::Integer(i) => format!("{}", i).into_bytes(),
                        Value::Buffer(b) => b.iter().map(|x| format!("{}", x)).collect::<Vec<_>>().join(",").into_bytes(),
                        _ => to_str(&a, w)?,
                    }),
                    0x98 => Value::String(match &a {
                        Value::Integer(i) => format!("0x{:X}", i).into_bytes(),
                        Value::Buffer(b) => b.iter().map(|x| format!("0x{:02X}", x)).collect::<Vec<_>>().join(",").into_bytes(),
                        _ => to_str(&a, w)?,
                    }),
                    _ => int(match &a {
                        Value::String(s) => {
                            let t = text(s);
                            let t = t.trim();
                            match t.strip_prefix("0x").or(t.strip_prefix("0X")) {
                                Some(h) => cut(u64::from_str_radix(h, 16).map_err(|_| Error::Type("a number", "a string"))?, w),
                                None => cut(t.parse::<u64>().map_err(|_| Error::Type("a number", "a string"))?, w),
                            }
                        }
                        _ => to_int(&a, w)?,
                    }),
                };
                let t = self.target(c, f)?;
                self.store(r.clone(), &t, f)?;
                r
            }
            0x9C => {
                // ToString: a buffer's bytes up to a nought (or the length given).
                let a = self.arg(c, f)?;
                let a = self.through(a)?;
                let len = self.int_arg(c, f)?;
                let b = to_buf(&a, w)?;
                let mut s: Vec<u8> = b.iter().copied().take_while(|&x| x != 0).collect();
                if len != self.ones() && (len as usize) < s.len() {
                    s.truncate(len as usize);
                }
                let r = Value::String(s);
                let t = self.target(c, f)?;
                self.store(r.clone(), &t, f)?;
                r
            }
            0x9D => {
                // CopyObject: the target becomes a copy, whatever it was.
                let v = self.arg(c, f)?;
                let v = self.through(v)?;
                let t = self.super_name(c, f)?;
                match &t {
                    Target::Named(o, _) => *o.borrow_mut() = deep(&v),
                    Target::Local(i) => f.locals[*i] = obj(deep(&v)),
                    Target::Arg(i) => f.args[*i] = obj(deep(&v)),
                    _ => self.store(v.clone(), &t, f)?,
                }
                v
            }
            0x9E => {
                // Mid
                let a = self.arg(c, f)?;
                let a = self.through(a)?;
                let i = self.int_arg(c, f)? as usize;
                let n = self.int_arg(c, f)? as usize;
                let r = match &a {
                    Value::String(s) => Value::String(s.get(i.min(s.len())..i.saturating_add(n).min(s.len())).unwrap_or(&[]).to_vec()),
                    Value::Buffer(s) => Value::Buffer(s.get(i.min(s.len())..i.saturating_add(n).min(s.len())).unwrap_or(&[]).to_vec()),
                    v => return Err(Error::Type("a string or buffer", kind(v))),
                };
                let t = self.target(c, f)?;
                self.store(r.clone(), &t, f)?;
                r
            }
            x if name::starts(x) => {
                c.at = start;
                let n = c.name()?;
                return self.name_value(&n, c, f);
            }
            _ => return Err(Error::BadOpcode(op as u16, start)),
        })
    }

    fn truth(&self, b: bool) -> Value {
        int(if b { self.ones() } else { 0 })
    }

    /// LEqual, LGreater, LLess: as integers, strings or buffers, by the first's kind.
    fn compare(&self, c: &mut Code, f: &mut Frame, op: u8) -> Result<bool, Error> {
        let w = self.wide.get();
        let a = self.arg(c, f)?;
        let a = self.through(a)?;
        let b = self.arg(c, f)?;
        let b = self.through(b)?;
        let ord = match &a {
            Value::String(x) => x.as_slice().cmp(&to_str(&b, w)?[..]),
            Value::Buffer(x) => x.as_slice().cmp(&to_buf(&b, w)?[..]),
            _ => to_int(&a, w)?.cmp(&to_int(&b, w)?),
        };
        Ok(match op {
            0x93 => ord.is_eq(),
            0x94 => ord.is_gt(),
            _ => ord.is_lt(),
        })
    }

    fn ext_arg(&self, c: &mut Code, f: &mut Frame, start: usize) -> Result<Value, Error> {
        let op = c.u8()?;
        let w = self.wide.get();
        Ok(match op {
            0x30 => int(1), // Revision (the interpreter's)
            0x31 => Value::Debug,
            0x33 => int(cut(self.host.nanos() / 100, w)),
            0x12 => {
                // CondRefOf: whether the object is there (and a reference to it if so).
                let found = match c.peek() {
                    Some(x) if name::starts(x) => {
                        let n = c.name()?;
                        self.find(&n, &f.scope).map(|(p, o)| Target::Named(o, p))
                    }
                    _ => Some(self.super_name(c, f)?),
                };
                let t = self.target(c, f)?;
                match found {
                    Some(s) => {
                        let r = self.reference(s, f)?;
                        self.store(Value::Ref(r), &t, f)?;
                        self.truth(true)
                    }
                    None => int(0),
                }
            }
            0x23 => {
                // Acquire: always free (see Release).
                self.super_name(c, f)?;
                c.le(2)?;
                int(0)
            }
            0x25 => {
                // Wait for an event: given if it was signalled, else timed out at once.
                let t = self.super_name(c, f)?;
                self.int_arg(c, f)?;
                match self.target_read(&t, f)? {
                    Value::Event(e) if e.get() > 0 => {
                        e.set(e.get() - 1);
                        int(0)
                    }
                    _ => int(self.ones()),
                }
            }
            0x28 | 0x29 => {
                let a = self.int_arg(c, f)?;
                let r = if op == 0x28 {
                    // FromBCD
                    let mut v = 0u64;
                    for k in (0..16).rev() {
                        v = v * 10 + ((a >> (4 * k)) & 0xF);
                    }
                    v
                } else {
                    let (mut v, mut x) = (0u64, a);
                    for k in 0..16 {
                        v |= (x % 10) << (4 * k);
                        x /= 10;
                    }
                    v
                };
                let t = self.target(c, f)?;
                self.store(int(cut(r, w)), &t, f)?;
                int(cut(r, w))
            }
            0x1F => {
                // LoadTable: one of the firmware's tables found by its signature and names;
                // nought if it isn't there.
                let mut a = Vec::new();
                for _ in 0..6 {
                    let v = self.arg(c, f)?;
                    a.push(self.through(v)?);
                }
                let s = |v: &Value| to_str(v, true).unwrap_or_default();
                match self.host.find_table(&s(&a[0]), &s(&a[1]), &s(&a[2])) {
                    None => int(0),
                    Some(t) => {
                        self.load_bytes(&t)?;
                        // (ParameterPath: where ParameterData goes, if it's there.)
                        let pp = s(&a[4]);
                        if !pp.is_empty() {
                            if let Ok(n) = Name::from_str(&text(&pp)) {
                                if let Some((_, o)) = self.find(&n, &f.scope) {
                                    self.store_named(a[5].clone(), &o)?;
                                }
                            }
                        }
                        int(self.loaded.get() as u64)
                    }
                }
            }
            _ => return Err(Error::BadOpcode(0x5B00 | op as u16, start)),
        })
    }

    /// A package's element: data, or a name: the object's value if it's there (a field is
    /// read, in a running method; while loading, the hardware isn't touched), else the name.
    fn element(&self, c: &mut Code, f: &mut Frame) -> Result<Value, Error> {
        match c.peek() {
            Some(x) if name::starts(x) => {
                let n = c.name()?;
                let Some((p, o)) = self.find(&n, &f.scope) else { return Ok(Value::Name(n)) };
                let v = o.borrow().clone();
                Ok(match v {
                    Value::Field(_) | Value::BufferField { .. } if f.method => self.read(&o)?,
                    Value::Integer(_) | Value::String(_) | Value::Buffer(_) | Value::Package(_) => deep(&v),
                    // (A device, a power resource, a method: kept as where it is, so what
                    // reads the package can find it: a fan's power resources, an interrupt's
                    // link device.)
                    _ => Value::Name(Name::path(&p)),
                })
            }
            _ => self.arg(c, f),
        }
    }

    /// A name used as a value: a method called (its arguments follow), or the object read.
    fn name_value(&self, n: &Name, c: &mut Code, f: &mut Frame) -> Result<Value, Error> {
        let Some((_, o)) = self.find(n, &f.scope) else {
            if !f.method {
                return Ok(Value::Name(n.clone()));
            }
            return Err(Error::NotFound(n.as_string()));
        };
        let v = o.borrow().clone();
        match v {
            Value::Method(m) => {
                let mut args = Vec::new();
                for _ in 0..m.args {
                    args.push(self.call_arg(c, f)?);
                }
                self.call(&m, args)
            }
            Value::Native(k) => {
                let a = self.arg(c, f)?;
                let a = self.through(a)?;
                self.native(k, &[a])
            }
            _ => self.read(&o),
        }
    }

    /// A method's argument: the object itself when it's a package, buffer or string named
    /// or held in a local or argument (passed by reference); otherwise a new one.
    fn call_arg(&self, c: &mut Code, f: &mut Frame) -> Result<Obj, Error> {
        let shared = |o: &Obj| matches!(&*o.borrow(), Value::Package(_) | Value::Buffer(_) | Value::String(_));
        match c.peek() {
            Some(x @ 0x60..=0x67) => {
                let o = f.locals[(x - 0x60) as usize].clone();
                if shared(&o) {
                    c.u8()?;
                    return Ok(o);
                }
            }
            Some(x @ 0x68..=0x6E) => {
                let o = f.args[(x - 0x68) as usize].clone();
                let t = match &*o.borrow() {
                    Value::Ref(Ref::Named(t)) | Value::Ref(Ref::Elem(t)) => t.clone(),
                    _ => o.clone(),
                };
                if shared(&t) {
                    c.u8()?;
                    return Ok(t);
                }
            }
            Some(x) if name::starts(x) => {
                let start = c.at;
                let n = c.name()?;
                if let Some((_, o)) = self.find(&n, &f.scope) {
                    if shared(&o) {
                        return Ok(o);
                    }
                }
                c.at = start;
            }
            _ => {}
        }
        let v = self.arg(c, f)?;
        Ok(obj(v))
    }

    /// An operand as the object itself, for what changes it in place (Index, Create*Field).
    fn obj_arg(&self, c: &mut Code, f: &mut Frame) -> Result<Obj, Error> {
        match c.peek() {
            Some(0x83) => {
                // DerefOf: the object referred to itself (`DerefOf (P [0]) [2] = x` changes
                // the package inside P).
                c.u8()?;
                let v = self.arg(c, f)?;
                Ok(match v {
                    Value::Ref(Ref::Named(o)) | Value::Ref(Ref::Elem(o)) => o,
                    Value::Ref(r) => obj(self.deref(&r)?),
                    other => obj(other),
                })
            }
            Some(x @ 0x60..=0x67) => {
                c.u8()?;
                Ok(f.locals[(x - 0x60) as usize].clone())
            }
            Some(x @ 0x68..=0x6E) => {
                c.u8()?;
                let o = f.args[(x - 0x68) as usize].clone();
                let r = match &*o.borrow() {
                    Value::Ref(Ref::Named(t)) | Value::Ref(Ref::Elem(t)) => Some(t.clone()),
                    _ => None,
                };
                Ok(r.unwrap_or(o))
            }
            Some(x) if name::starts(x) => {
                let start = c.at;
                let n = c.name()?;
                match self.find(&n, &f.scope) {
                    Some((_, o)) if !matches!(&*o.borrow(), Value::Method(_) | Value::Native(_) | Value::Field(_) | Value::BufferField { .. }) => {
                        Ok(o)
                    }
                    _ => {
                        c.at = start;
                        let v = self.arg(c, f)?;
                        Ok(obj(v))
                    }
                }
            }
            _ => {
                let v = self.arg(c, f)?;
                Ok(match v {
                    Value::Ref(Ref::Named(o)) | Value::Ref(Ref::Elem(o)) => o,
                    other => obj(other),
                })
            }
        }
    }

    /// Where something is stored (SuperName).
    fn super_name(&self, c: &mut Code, f: &mut Frame) -> Result<Target, Error> {
        let start = c.at;
        let op = c.peek().ok_or(Error::Truncated)?;
        Ok(match op {
            0x60..=0x67 => {
                c.u8()?;
                Target::Local((op - 0x60) as usize)
            }
            0x68..=0x6E => {
                c.u8()?;
                Target::Arg((op - 0x68) as usize)
            }
            0x00 => {
                c.u8()?;
                Target::None
            }
            0x5B if c.b.get(c.at + 1) == Some(&0x31) => {
                c.at += 2;
                Target::Debug
            }
            x if name::starts(x) => {
                let n = c.name()?;
                match self.find(&n, &f.scope) {
                    Some((p, o)) => {
                        // A method here is called, and its result is where it goes.
                        let m = match &*o.borrow() {
                            Value::Method(m) => Some(m.clone()),
                            _ => None,
                        };
                        match m {
                            Some(m) => {
                                let mut args = Vec::new();
                                for _ in 0..m.args {
                                    args.push(self.call_arg(c, f)?);
                                }
                                match self.call(&m, args)? {
                                    Value::Ref(r) => Target::Ref(r),
                                    _ => Target::None,
                                }
                            }
                            None => Target::Named(o, p),
                        }
                    }
                    None => return Err(Error::NotFound(n.as_string())),
                }
            }
            _ => {
                // RefOf, DerefOf, Index (and anything else giving a reference).
                let v = self.arg(c, f)?;
                match v {
                    Value::Ref(r) => Target::Ref(r),
                    Value::String(s) if c.b[start] == 0x83 => {
                        let n = Name::from_str(&text(&s))?;
                        let (p, o) = self.find(&n, &f.scope).ok_or(Error::NotFound(text(&s)))?;
                        Target::Named(o, p)
                    }
                    other => Target::Temp(obj(other)),
                }
            }
        })
    }

    /// A Target: a SuperName, or nothing (0).
    fn target(&self, c: &mut Code, f: &mut Frame) -> Result<Target, Error> {
        if !c.more() {
            return Ok(Target::None);
        }
        self.super_name(c, f)
    }

    fn target_value(&self, c: &mut Code, f: &mut Frame) -> Result<Option<Value>, Error> {
        let t = self.super_name(c, f)?;
        Ok(match t {
            Target::Named(o, _) => Some(o.borrow().clone()),
            _ => None,
        })
    }

    fn target_read(&self, t: &Target, f: &Frame) -> Result<Value, Error> {
        match t {
            Target::None | Target::Debug => Ok(int(0)),
            Target::Local(i) => Ok(f.locals[*i].borrow().clone()),
            Target::Arg(i) => {
                let v = f.args[*i].borrow().clone();
                match v {
                    Value::Ref(r) => self.deref(&r),
                    other => Ok(other),
                }
            }
            Target::Named(o, _) | Target::Temp(o) => self.read(o),
            Target::Ref(r) => self.deref(r),
        }
    }

    fn reference(&self, t: Target, f: &Frame) -> Result<Ref, Error> {
        Ok(match t {
            Target::Named(o, _) => Ref::Named(o),
            Target::Local(i) => match &*f.locals[i].borrow() {
                Value::Ref(r) => r.clone(),
                _ => Ref::Named(f.locals[i].clone()),
            },
            Target::Arg(i) => match &*f.args[i].borrow() {
                Value::Ref(r) => r.clone(),
                _ => Ref::Named(f.args[i].clone()),
            },
            Target::Ref(r) => r,
            Target::Temp(o) => Ref::Named(o),
            Target::None | Target::Debug => return Err(Error::Type("an object", "nothing")),
        })
    }

    /// A Store (ACPI 19.3.5.8): to a local, as it is; to a named object, converted to its
    /// kind; to a field, written.
    fn store(&self, v: Value, t: &Target, f: &mut Frame) -> Result<(), Error> {
        match t {
            Target::None => Ok(()),
            Target::Debug => {
                self.host.say(format_args!("debug: {}", self.show(&v)));
                Ok(())
            }
            Target::Local(i) => {
                f.locals[*i] = obj(deep(&v));
                Ok(())
            }
            Target::Arg(i) => {
                let r = match &*f.args[*i].borrow() {
                    Value::Ref(r) => Some(r.clone()),
                    _ => None,
                };
                match r {
                    Some(r) => self.store_ref(v, &r),
                    None => {
                        f.args[*i] = obj(deep(&v));
                        Ok(())
                    }
                }
            }
            Target::Named(o, _) => self.store_named(v, o),
            Target::Ref(r) => self.store_ref(v, r),
            Target::Temp(_) => Ok(()),
        }
    }

    fn store_ref(&self, v: Value, r: &Ref) -> Result<(), Error> {
        match r {
            Ref::Named(o) => self.store_named(v, o),
            Ref::Elem(o) => {
                // (A package's element takes the value as it is, unless it's a field.)
                if matches!(&*o.borrow(), Value::Field(_) | Value::BufferField { .. }) {
                    return self.store_named(v, o);
                }
                *o.borrow_mut() = deep(&v);
                Ok(())
            }
            Ref::Byte(o, i) => {
                let x = to_int(&v, self.wide.get())? as u8;
                match &mut *o.borrow_mut() {
                    Value::Buffer(b) | Value::String(b) => {
                        *b.get_mut(*i).ok_or(Error::Index)? = x;
                        Ok(())
                    }
                    v => Err(Error::Type("a buffer", kind(v))),
                }
            }
        }
    }

    fn store_named(&self, v: Value, o: &Obj) -> Result<(), Error> {
        let w = self.wide.get();
        let cur = o.borrow().clone();
        let new = match cur {
            Value::Integer(_) => int(to_int(&v, w)?),
            Value::String(_) => Value::String(to_str(&v, w)?),
            Value::Buffer(old) => {
                // ACPICA's way: the target keeps its length (cut, or filled with noughts).
                let src = to_buf(&v, w)?;
                if old.is_empty() {
                    Value::Buffer(src)
                } else {
                    let mut b = vec![0u8; old.len()];
                    let n = src.len().min(b.len());
                    b[..n].copy_from_slice(&src[..n]);
                    Value::Buffer(b)
                }
            }
            Value::Field(fl) => return field::write(self, &fl, &v),
            Value::BufferField { buf, bit, bits } => {
                let src = match &v {
                    Value::Buffer(_) | Value::String(_) => to_buf(&v, w)?,
                    _ => to_int(&v, w)?.to_le_bytes().to_vec(),
                };
                return match &mut *buf.borrow_mut() {
                    Value::Buffer(b) => {
                        field::put_bits(b, bit, bits, &src);
                        Ok(())
                    }
                    v => Err(Error::Type("a buffer", kind(v))),
                };
            }
            Value::Method(_) | Value::Native(_) | Value::Device | Value::Processor | Value::ThermalZone | Value::PowerResource
            | Value::Mutex | Value::Event(_) | Value::Region(_) | Value::Scope => {
                return Err(Error::Type("data", kind(&cur)));
            }
            Value::Ref(r) => return self.store_ref(v, &r),
            _ => deep(&v),
        };
        *o.borrow_mut() = new;
        Ok(())
    }

    /// A value as text, for the debug object.
    pub fn show(&self, v: &Value) -> String {
        match v {
            Value::Integer(i) => format!("{:#x}", i),
            Value::String(s) => format!("\"{}\"", text(s)),
            Value::Buffer(b) => format!("{:02x?}", b),
            Value::Package(p) => format!("package of {}", p.len()),
            Value::Name(n) => format!("{}", n),
            other => String::from(kind(other)),
        }
    }
}

fn share(h: &Rc<Holder>) -> Holder {
    match &**h {
        Holder::Region(r) => Holder::Region(r.clone()),
        Holder::Index { index, data } => Holder::Index { index: index.clone(), data: data.clone() },
        Holder::Bank { region, bank, value } => Holder::Bank { region: region.clone(), bank: bank.clone(), value: *value },
    }
}

/// Where a definition whose length is written ends (to skip one that fails while loading).
fn skip_end(c: &mut Code) -> Option<usize> {
    let op = c.u8().ok()?;
    let with_len = match op {
        0x10 | 0x14 | 0xA0 | 0xA2 | 0x11 | 0x12 | 0x13 => true,
        0x5B => matches!(c.u8().ok()?, 0x81 | 0x82 | 0x83 | 0x84 | 0x85 | 0x86 | 0x87),
        _ => false,
    };
    if !with_len {
        return None;
    }
    let end = c.pkg().ok()?;
    // (An If's Else goes with it.)
    if op == 0xA0 && c.b.get(end) == Some(&0xA1) {
        let mut e = Code { b: c.b, at: end + 1, end: c.end };
        return e.pkg().ok();
    }
    Some(end)
}
