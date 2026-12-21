/*
 * acpitest's corners: AML that real firmware seldom or never runs (none of the 91 machines'
 * tables reached most of it), so `acpitest ab tests/corners tests/corners32` holds the
 * interpreter in Bravo to the Rust it replaced where the laptops can't: unsigned 64-bit sums
 * that wrap, shifts of 32 places and more, every kind of Match, conversions between numbers,
 * strings and buffers, fields of every width and update rule in memory, I/O and PCI space,
 * index and bank fields, buffer fields that straddle bytes, Switch, recursion, mutexes and
 * events, stores that convert, references through arguments, and the errors (dividing by
 * nought, an index past the end, a local never set, calls too deep, a loop that never ends).
 * `acpitest ab` runs the methods T000 to T03F on every device as well as the usual forty-four.
 * Build with `iasl -f -oa dsdt.asl` (-oa so iasl leaves the sums for the interpreter; -f
 * because some of these are meant to fail); tests/corners32 is the same table as revision 1,
 * where integers are 32 bits: make it with the sed line in tools/README.md.
 */
DefinitionBlock ("", "DSDT", 1, "THEOS", "CORNER32", 1)
{
    Name (NINT, 0x05)
    Name (NSTR, "hello")
    Name (NBUF, Buffer (0x04) {})
    Name (PKGN, Package (0x05)
    {
        \_SB.CORN,
        \_SB.NOPE,
        NINT,
        "text",
        Package (0x02) { One, Buffer (0x02) { 0x0A, 0x0B } }
    })
    Mutex (MUT0, 0x00)
    Event (EVT0)

    Method (FACT, 1, NotSerialized)
    {
        If ((Arg0 <= One)) { Return (One) }
        Return ((Arg0 * FACT ((Arg0 - One))))
    }

    Method (FIB, 1, NotSerialized)
    {
        If ((Arg0 < 0x02)) { Return (Arg0) }
        Return ((FIB ((Arg0 - One)) + FIB ((Arg0 - 0x02))))
    }

    Method (DEEP, 1, NotSerialized)
    {
        Return (DEEP ((Arg0 + One)))
    }

    Method (SETA, 1, NotSerialized)
    {
        Arg0 = "set through"
    }

    Method (MODP, 1, NotSerialized)
    {
        Arg0 [Zero] = 0x63
        Arg0 = 0x05
    }

    Scope (\_SB)
    {
        Device (PCI0)
        {
            Name (_HID, EisaId ("PNP0A08"))
            Name (_BBN, 0x02)
            Device (DEV1)
            {
                Name (_ADR, 0x001F0003)
                OperationRegion (PCIR, PCI_Config, 0x40, 0x10)
                Field (PCIR, DWordAcc, NoLock, Preserve)
                {
                    PC40,   32,
                    PC44,   8,
                        ,   4,
                    PC4C,   9
                }
            }
        }

        Device (CORN)
        {
            Name (_HID, "THEO0001")
            OperationRegion (MEMR, SystemMemory, 0x00100000, 0x0100)
            Field (MEMR, AnyAcc, NoLock, Preserve)
            {
                F000,   8,
                F008,   3,
                F011,   13,
                F024,   17,
                    ,   7,
                F048,   64,
                F112,   72,
                Offset (0x20),
                F256,   1,
                F257,   31
            }
            Field (MEMR, DWordAcc, NoLock, WriteAsOnes)
            {
                Offset (0x30),
                    ,   4,
                G004,   8,
                G012,   20
            }
            Field (MEMR, ByteAcc, NoLock, WriteAsZeros)
            {
                Offset (0x40),
                    ,   2,
                H002,   3
            }
            Field (MEMR, QWordAcc, NoLock, Preserve)
            {
                Offset (0x48),
                    ,   60,
                Q060,   8
            }
            Field (MEMR, WordAcc, NoLock, Preserve)
            {
                Offset (0x50),
                IDX0,   16,
                DAT0,   16
            }
            IndexField (IDX0, DAT0, ByteAcc, NoLock, Preserve)
            {
                Offset (0x10),
                IF00,   8,
                IF08,   16,
                    ,   3,
                IF27,   5
            }
            Field (MEMR, ByteAcc, NoLock, Preserve)
            {
                Offset (0x60),
                BNK0,   8
            }
            BankField (MEMR, BNK0, 0x02, ByteAcc, NoLock, Preserve)
            {
                Offset (0x70),
                BF00,   8
            }
            OperationRegion (IOR, SystemIO, 0x80, 0x10)
            Field (IOR, AnyAcc, NoLock, Preserve)
            {
                P80,    8,
                P81,    16,
                    ,   5,
                P84,    11
            }
            OperationRegion (SMB, SMBus, 0x00, 0x0100)
            Field (SMB, BufferAcc, NoLock, Preserve)
            {
                Offset (0x10),
                AccessAs (BufferAcc, AttribByte),
                SMB0,   8
            }

            // Sums, products and shifts, at 64 bits (or 32 in corners32).
            Method (T000, 0, Serialized)
            {
                Name (R, Package (0x28) {})
                Local0 = Ones
                R [0x00] = (Local0 + One)
                R [0x01] = (Zero - One)
                R [0x02] = (0xFFFFFFFF * 0xFFFFFFFF)
                R [0x03] = (0x123456789ABCDEF0 * 0x10)
                Divide (Ones, 0x07, Local1, Local2)
                R [0x04] = Local1
                R [0x05] = Local2
                R [0x06] = (0x8000000000000000 / 0x03)
                R [0x07] = (0x8000000000000000 % 0x07)
                Local3 = One
                R [0x08] = (Local3 << Zero)
                R [0x09] = (Local3 << 0x1F)
                R [0x0A] = (Local3 << 0x20)
                R [0x0B] = (Local3 << 0x3F)
                R [0x0C] = (Local3 << 0x40)
                R [0x0D] = (Local3 << 0x64)
                Local4 = 0x8000000000000000
                R [0x0E] = (Local4 >> 0x3F)
                R [0x0F] = (Local4 >> 0x40)
                R [0x10] = (Local4 >> 0x20)
                R [0x11] = ~Zero
                R [0x12] = NAnd (0xF0F0, 0xFF00)
                R [0x13] = NOr (0xF0F0, 0x0F00)
                R [0x14] = (0xF0F0 ^ 0xFF00)
                R [0x15] = FindSetLeftBit (Zero)
                R [0x16] = FindSetLeftBit (0x8000000000000000)
                R [0x17] = FindSetLeftBit (One)
                R [0x18] = FindSetRightBit (Zero)
                R [0x19] = FindSetRightBit (0x8000000000000000)
                R [0x1A] = FindSetRightBit (0x0100)
                Local5 = 0x05
                Local5++
                R [0x1B] = Local5
                Local6 = Zero
                Local6--
                R [0x1C] = Local6
                R [0x1D] = ToBCD (0x0012D687)
                R [0x1E] = FromBCD (0x9876)
                R [0x1F] = ToBCD (Ones)
                R [0x20] = (Ones > Zero)
                R [0x21] = (0x8000000000000000 < 0x7FFFFFFFFFFFFFFF)
                R [0x22] = ((0x05 == 0x05) && (0x06 != 0x05))
                R [0x23] = !0x05
                R [0x24] = ((Zero || 0x02) && One)
                R [0x25] = Mod (0x10, 0x03)
                R [0x26] = (0x80000000 + 0x80000000)
                R [0x27] = (0xFFFFFFFF + One)
                Return (R)
            }

            // Every kind of Match, equal values included.
            Method (T001, 0, Serialized)
            {
                Name (P, Package (0x07)
                {
                    One, 0x05, 0x09, 0x05, "7", Buffer (One) { 0x03 }, Ones
                })
                Name (R, Package (0x10) {})
                R [0x00] = Match (P, MTR, Zero, MTR, Zero, Zero)
                R [0x01] = Match (P, MEQ, 0x05, MTR, Zero, Zero)
                R [0x02] = Match (P, MEQ, 0x05, MTR, Zero, 0x02)
                R [0x03] = Match (P, MLE, 0x05, MGE, 0x05, Zero)
                R [0x04] = Match (P, MLT, 0x05, MTR, Zero, Zero)
                R [0x05] = Match (P, MGE, 0x09, MTR, Zero, Zero)
                R [0x06] = Match (P, MGT, 0x05, MLT, 0x09, Zero)
                R [0x07] = Match (P, MEQ, 0x07, MTR, Zero, Zero)
                R [0x08] = Match (P, MEQ, 0x03, MTR, Zero, Zero)
                R [0x09] = Match (P, MGT, 0x09, MTR, Zero, Zero)
                R [0x0A] = Match (P, MEQ, Ones, MTR, Zero, Zero)
                R [0x0B] = Match (P, MLE, One, MTR, Zero, Zero)
                R [0x0C] = Match (P, MGE, One, MLE, One, One)
                R [0x0D] = Match (P, MLE, 0x05, MLE, 0x05, 0x02)
                R [0x0E] = Match (P, MLT, 0x09, MGT, 0x05, Zero)
                R [0x0F] = Match (P, MGE, 0x05, MLE, 0x05, 0x04)
                Return (R)
            }

            // Strings, buffers and the conversions between them.
            Method (T002, 0, Serialized)
            {
                Name (R, Package (0x28) {})
                R [0x00] = ToHexString (0x1F)
                R [0x01] = ToHexString (Buffer (0x03) { 0x01, 0xAB, 0xFF })
                R [0x02] = ToDecimalString (0x3039)
                R [0x03] = ToDecimalString (Buffer (0x03) { 0x01, 0x02, 0xFA })
                R [0x04] = ToString (Buffer (0x04) { 0x41, 0x42, 0x00, 0x43 }, Ones)
                R [0x05] = ToString (Buffer (0x03) { 0x41, 0x42, 0x43 }, 0x02)
                R [0x06] = ToInteger ("0x1F")
                R [0x07] = ToInteger ("123")
                R [0x08] = ToInteger ("0X10")
                R [0x09] = ToInteger (Buffer (0x09) { 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09 })
                R [0x0A] = ToBuffer ("AB")
                R [0x0B] = ToBuffer (0x0102)
                R [0x0C] = Concatenate ("abc", "def")
                R [0x0D] = Concatenate ("abc", 0x1F)
                R [0x0E] = Concatenate (One, 0x02)
                R [0x0F] = Concatenate (Buffer (0x02) { 0x01, 0x02 }, Buffer (One) { 0x03 })
                R [0x10] = Concatenate (Buffer (0x02) { 0x01, 0x02 }, "xy")
                R [0x11] = Concatenate (0x0102, Buffer (One) { 0x09 })
                R [0x12] = Mid ("hello", One, 0x03)
                R [0x13] = Mid ("hello", 0x04, 0x0A)
                R [0x14] = Mid ("hello", 0x09, 0x02)
                R [0x15] = Mid (Buffer (0x04) { 0x01, 0x02, 0x03, 0x04 }, 0x02, 0x05)
                Local4 = "hello"
                R [0x16] = SizeOf (Local4)
                Local5 = Buffer (0x0A) {}
                R [0x17] = SizeOf (Local5)
                Local6 = Package (0x03) {}
                R [0x18] = SizeOf (Local6)
                R [0x19] = ("abc" == "abc")
                R [0x1A] = ("abc" < "abd")
                R [0x1B] = ("ab" < "abc")
                R [0x1C] = ("abc" > "ab")
                R [0x1D] = (Buffer (0x02) { 0x01, 0x02 } == Buffer (0x02) { 0x01, 0x02 })
                R [0x1E] = (Buffer (0x02) { 0x01, 0x03 } > Buffer (0x03) { 0x01, 0x02, 0x09 })
                R [0x1F] = ("10" == 0x10)
                R [0x20] = (0x10 == "0x10")
                R [0x21] = ("" == "")
                R [0x22] = ConcatenateResTemplate (ResourceTemplate ()
                    {
                        IO (Decode16, 0x0060, 0x0060, 0x00, 0x01)
                    }, ResourceTemplate ()
                    {
                        IRQNoFlags () {1}
                    })
                R [0x23] = ToHexString ("already")
                R [0x24] = ToDecimalString ("already")
                R [0x25] = (0x05 + "0x03")
                R [0x26] = ("12" + One)
                R [0x27] = (Buffer (0x02) { 0x01, 0x02 } + One)
                Return (R)
            }

            // Fields within a buffer, indexes, references and kinds of things.
            Method (T003, 0, Serialized)
            {
                Name (B, Buffer (0x10)
                {
                    0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08,
                    0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E, 0x0F, 0x10
                })
                CreateBitField (B, 0x09, BT09)
                CreateByteField (B, 0x03, BY03)
                CreateWordField (B, 0x05, WD05)
                CreateDWordField (B, 0x07, DW07)
                CreateQWordField (B, 0x08, QW08)
                CreateField (B, 0x0D, 0x11, CF13)
                CreateField (B, 0x04, 0x46, CF04)
                Name (R, Package (0x18) {})
                R [0x00] = BT09
                R [0x01] = BY03
                R [0x02] = WD05
                R [0x03] = DW07
                R [0x04] = QW08
                R [0x05] = CF13
                R [0x06] = CF04
                BT09 = Zero
                BY03 = 0x01FF
                WD05 = 0x00ABCDEF
                CF13 = 0xFFFFFFFF
                R [0x07] = B
                CF04 = Buffer (0x02) { 0xAA, 0xBB }
                R [0x08] = B
                B [Zero] = 0x77
                R [0x09] = DerefOf (B [Zero])
                R [0x0A] = DerefOf (B [0x0F])
                Local0 = "ABCD"
                Local0 [One] = 0x7A
                R [0x0B] = Local0
                Local1 = Package (0x04)
                    {
                        One, "two", Buffer (One) { 0x03 }, Package (0x02) { 0x04, 0x05 }
                    }
                R [0x0C] = DerefOf (DerefOf (Local1 [0x03]) [One])
                R [0x0D] = ObjectType (Local1)
                R [0x0E] = ObjectType (B)
                R [0x0F] = ObjectType (BT09)
                R [0x10] = ObjectType (\_SB.CORN)
                R [0x11] = ObjectType (\_SB.CORN.MEMR)
                R [0x12] = ObjectType (F000)
                R [0x13] = ObjectType (\MUT0)
                R [0x14] = CondRefOf (\_SB.NOPE)
                R [0x15] = CondRefOf (\_SB.CORN.F000, Local2)
                R [0x16] = SizeOf (Local1)
                Local3 = RefOf (Local1)
                R [0x17] = SizeOf (DerefOf (Local3))
                Return (R)
            }

            // Loops, Switch and recursion.
            Method (T004, 0, Serialized)
            {
                Name (R, Package (0x08) {})
                Local0 = Zero
                Local1 = Zero
                While (One)
                {
                    Local0++
                    If ((Local0 > 0x14)) { Break }
                    If (((Local0 % 0x03) == Zero)) { Continue }
                    Local1 += Local0
                }
                R [Zero] = Local0
                R [One] = Local1
                Local2 = Zero
                Switch (ToInteger (0x05))
                {
                    Case (One) { Local2 = 0x0A }
                    Case (Package () { 0x04, 0x05, 0x06 }) { Local2 = 0x14 }
                    Default { Local2 = 0x1E }
                }
                R [0x02] = Local2
                Switch ("abc")
                {
                    Case ("abd") { Local2 = One }
                    Case ("abc") { Local2 = 0x02 }
                }
                R [0x03] = Local2
                R [0x04] = \FACT (0x0A)
                R [0x05] = \FIB (0x0C)
                R [0x06] = \FACT (0x15)
                Return (R)
            }

            // Fields of every width and update rule in memory, index and bank fields.
            Method (T005, 0, Serialized)
            {
                Name (R, Package (0x14) {})
                F000 = 0x01FF
                F008 = 0x0F
                F011 = 0x1ABC
                F024 = 0x0001FFFF
                F048 = 0x0123456789ABCDEF
                F112 = Buffer (0x09) { 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09 }
                F256 = One
                F257 = 0x12345678
                G004 = 0xAB
                G012 = 0x000FFFFF
                H002 = 0x05
                Q060 = 0xA5
                R [0x00] = F000
                R [0x01] = F008
                R [0x02] = F011
                R [0x03] = F024
                R [0x04] = F048
                R [0x05] = F112
                R [0x06] = F256
                R [0x07] = F257
                R [0x08] = G004
                R [0x09] = G012
                R [0x0A] = H002
                R [0x0B] = Q060
                IF00 = 0x12
                IF08 = 0x3456
                IF27 = 0x1F
                R [0x0C] = IF00
                R [0x0D] = IF08
                R [0x0E] = IF27
                BF00 = 0x99
                R [0x0F] = BF00
                R [0x10] = BNK0
                R [0x11] = SizeOf (F112)
                R [0x12] = ObjectType (F112)
                R [0x13] = F048
                Return (R)
            }

            // I/O ports and PCI configuration space.
            Method (T006, 0, Serialized)
            {
                Name (R, Package (0x06) {})
                P80 = 0x12
                P81 = 0x3456
                P84 = 0x07FF
                R [Zero] = P80
                R [One] = P81
                R [0x02] = P84
                \_SB.PCI0.DEV1.PC40 = 0x11223344
                \_SB.PCI0.DEV1.PC4C = 0x01FF
                R [0x03] = \_SB.PCI0.DEV1.PC40
                R [0x04] = \_SB.PCI0.DEV1.PC44
                R [0x05] = \_SB.PCI0.DEV1.PC4C
                Return (R)
            }

            // Mutexes, events, waiting, the clock and Notify.
            Method (T007, 0, Serialized)
            {
                Name (R, Package (0x06) {})
                R [Zero] = Acquire (\MUT0, 0xFFFF)
                Release (\MUT0)
                Signal (\EVT0)
                R [One] = Wait (\EVT0, 0x0A)
                R [0x02] = Wait (\EVT0, 0x0A)
                Reset (\EVT0)
                Stall (0x32)
                Sleep (0x05)
                Notify (\_SB.CORN, 0x80)
                Notify (\_SB.PCI0.DEV1, 0x02)
                R [0x03] = Timer
                Debug = "corner debug"
                Debug = Package (0x02) { One, "x" }
                R [0x04] = Revision
                R [0x05] = (Timer > Zero)
                Return (R)
            }

            // What the operating system says it is.
            Method (T008, 0, Serialized)
            {
                Name (R, Package (0x06) {})
                R [Zero] = \_REV
                R [One] = \_OS
                R [0x02] = \_OSI ("Windows 2015")
                R [0x03] = \_OSI ("Linux")
                R [0x04] = \_OSI ("Module Device")
                R [0x05] = CondRefOf (\_OSI)
                Return (R)
            }

            // Stores that convert, CopyObject, and references through arguments.
            Method (T009, 0, Serialized)
            {
                Name (R, Package (0x0A) {})
                \NINT = "0x1F"
                R [Zero] = \NINT
                \NSTR = 0x1234
                R [One] = \NSTR
                \NBUF = "abcdefg"
                R [0x02] = \NBUF
                \NBUF = 0x01020304050607
                R [0x03] = \NBUF
                CopyObject ("now a string", \NINT)
                R [0x04] = \NINT
                R [0x05] = ObjectType (\NINT)
                \SETA (RefOf (\NSTR))
                R [0x06] = \NSTR
                Local0 = Package (0x02) { One, 0x02 }
                \MODP (Local0)
                R [0x07] = Local0
                R [0x08] = SizeOf (\NBUF)
                R [0x09] = \PKGN
                Return (R)
            }

            // A package of names, as firmware gives power resources and devices.
            Method (T00A, 0, NotSerialized)
            {
                Return (\PKGN)
            }

            // And the errors, one to a method.
            Method (T010, 0, NotSerialized)
            {
                Local0 = Zero
                Return ((0x05 / Local0))
            }

            Method (T011, 0, NotSerialized)
            {
                Local0 = Package (0x02) {}
                Return (DerefOf (Local0 [0x05]))
            }

            Method (T012, 0, NotSerialized)
            {
                Return (Local3)
            }

            Method (T013, 0, NotSerialized)
            {
                Return (\DEEP (Zero))
            }

            Method (T014, 0, NotSerialized)
            {
                Local0 = Zero
                While (One)
                {
                    Local0++
                }
                Return (Local0)
            }

            Method (T015, 0, NotSerialized)
            {
                Return (SMB0)
            }

            Method (T016, 0, NotSerialized)
            {
                Return (Mod (0x05, Zero))
            }

            Method (T017, 0, NotSerialized)
            {
                Local0 = Buffer (0x02) { 0x01, 0x02 }
                Local0 [0x04] = One
                Return (Local0)
            }

            Method (T018, 0, NotSerialized)
            {
                Return (\_SB.NOPE)
            }

            Method (T019, 0, NotSerialized)
            {
                Return (FromBCD (0xFA))
            }

            Method (T01A, 0, NotSerialized)
            {
                Return (ToInteger ("not a number"))
            }

            Method (T01B, 0, NotSerialized)
            {
                Return (Concatenate (Package (One) { One }, One))
            }

            Method (T01C, 2, NotSerialized)
            {
                Return ((Arg0 + Arg1))
            }

            Method (T01D, 0, NotSerialized)
            {
                Local0 = 0x05
                Return (DerefOf (Local0))
            }
        }
    }
}
