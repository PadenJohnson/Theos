#!/usr/bin/env python3
"""The second kind of listening network worked out plainly (numpy, no PyTorch): Moonshine,
by Useful Sensors (MIT licence), from its published weights (model.safetensors, config.json
and tokenizer.json of UsefulSensors/moonshine-tiny or -base on Hugging Face): what Theos's
own (`src/parts/listen_writer.bravo`) has to give. Sound -> three tables over stretches of
it -> layers that attend -> the words, a piece at a time, capitals and marks and all.

    ref2.py MODEL_FOLDER FILE...                      what's said in each sound file
    ref2.py MODEL_FOLDER --wer FOLDER N [--loud] [--words OUT]
                                                      N of LibriSpeech's recordings: the words
                                                      wrong; OUT: each one's name, a tab, what
                                                      was written (what `bravotest listen`
                                                      holds the part to, as
                                                      ~/.cache/theos-listen/ref-words-2.txt)
    (--halves anywhere: with the network's numbers as a listening file keeps them, two bytes
    each, which is what the part works with)
"""
import json, math, os, struct, subprocess, sys, time, re
import numpy as np

def tensors(path):
    f = open(path, 'rb'); n = struct.unpack('<Q', f.read(8))[0]; head = json.loads(f.read(n)); base = 8 + n
    data = np.fromfile(path, dtype=np.uint8)
    out = {}
    for k, v in head.items():
        if k == '__metadata__': continue
        a, b = v['data_offsets']; assert v['dtype'] == 'F32'
        out[k] = np.frombuffer(data[base + a:base + b].tobytes(), dtype=np.float32).reshape(v['shape'])
    return out

erf = np.vectorize(math.erf, otypes=[np.float64])
def gelu(x): return (0.5 * x.astype(np.float64) * (1.0 + erf(x.astype(np.float64) / math.sqrt(2.0)))).astype(np.float32)
def silu(x): return (x / (1.0 + np.exp(-x.astype(np.float64)))).astype(np.float32)
def layer_norm(x, w):  # x: (T, dim)
    m = x.mean(axis=-1, keepdims=True); v = x.var(axis=-1, keepdims=True)
    return ((x - m) / np.sqrt(v + 1e-5) * w).astype(np.float32)
def softmax(x):
    x = x - x.max(axis=-1, keepdims=True); e = np.exp(x); return e / e.sum(axis=-1, keepdims=True)

class Moon:
    def __init__(self, folder, halves=False):
        self.t = tensors(folder + '/model.safetensors'); c = json.load(open(folder + '/config.json'))
        # (--halves: the numbers as a listening file keeps them, two bytes each.)
        if halves: self.t = {k: v.astype(np.float16).astype(np.float32) for k, v in self.t.items()}
        self.dim = c['hidden_size']; self.heads = c['encoder_num_attention_heads']; self.hd = self.dim // self.heads
        self.enc_layers = c['encoder_num_hidden_layers']; self.dec_layers = c['decoder_num_hidden_layers']
        self.rot = int(self.hd * c.get('partial_rotary_factor', 1.0)); self.theta = c.get('rope_theta', 10000.0)
        self.inv = (1.0 / (self.theta ** (np.arange(0, self.rot, 2, dtype=np.float32) / self.rot))).astype(np.float32)
        self.bos = c['decoder_start_token_id']; self.eos = c['eos_token_id']
        tok = json.load(open(folder + '/tokenizer.json')); v = tok['model']['vocab']
        self.piece = [b''] * c['vocab_size']
        for s, i in v.items():
            m = re.fullmatch(r'<0x([0-9A-Fa-f]{2})>', s)
            self.piece[i] = bytes([int(m[1], 16)]) if m else s.replace('▁', ' ').encode()
        for a in tok['added_tokens']: self.piece[a['id']] = b''
    def turn(self, x, first):  # x: (heads, T, hd): the first `rot` of each head's numbers turned by where they stand
        pos = np.arange(first, first + x.shape[1], dtype=np.float32)
        ang = pos[:, None] * self.inv[None, :]
        c = np.cos(ang).astype(np.float32); s = np.sin(ang).astype(np.float32)
        y = x.copy(); a = x[..., 0:self.rot:2]; b = x[..., 1:self.rot:2]
        y[..., 0:self.rot:2] = a * c - b * s; y[..., 1:self.rot:2] = b * c + a * s
        return y
    def split(self, x): return x.reshape(x.shape[0], self.heads, self.hd).transpose(1, 0, 2)  # (heads, T, hd)
    def join(self, x): return x.transpose(1, 0, 2).reshape(x.shape[1], self.dim)
    def attend(self, q, k, v):  # (heads, T, hd), (heads, S, hd) x2
        w = softmax(np.matmul(q, k.transpose(0, 2, 1)) * (self.hd ** -0.5))
        return np.matmul(w, v)
    def encode(self, audio):
        t = self.t; p = 'model.encoder.'
        fr = np.lib.stride_tricks.sliding_window_view(audio, 127)[::64]
        h = np.tanh(fr @ t[p + 'conv1.weight'][:, 0, :].T)
        h = (h - h.mean()) / np.sqrt(h.var() + 1e-5) * t[p + 'groupnorm.weight'] + t[p + 'groupnorm.bias']
        for name, k, s in [('conv2', 7, 3), ('conv3', 3, 2)]:
            w = t[p + name + '.weight']; fr = np.lib.stride_tricks.sliding_window_view(h, k, axis=0)[::s]
            h = gelu(fr.reshape(fr.shape[0], -1) @ w.reshape(w.shape[0], -1).T + t[p + name + '.bias'])
        h = h.astype(np.float32)
        for i in range(self.enc_layers):
            l = p + 'layers.%d.' % i
            x = layer_norm(h, t[l + 'input_layernorm.weight'])
            q = self.turn(self.split(x @ t[l + 'self_attn.q_proj.weight'].T), 0)
            k = self.turn(self.split(x @ t[l + 'self_attn.k_proj.weight'].T), 0)
            v = self.split(x @ t[l + 'self_attn.v_proj.weight'].T)
            h = h + self.join(self.attend(q, k, v)) @ t[l + 'self_attn.o_proj.weight'].T
            x = layer_norm(h, t[l + 'post_attention_layernorm.weight'])
            x = gelu(x @ t[l + 'mlp.fc1.weight'].T + t[l + 'mlp.fc1.bias'])
            h = h + x @ t[l + 'mlp.fc2.weight'].T + t[l + 'mlp.fc2.bias']
        return layer_norm(h, t[p + 'layer_norm.weight'])
    def decode(self, enc, most, loud=False):
        t = self.t; p = 'model.decoder.'; E = t[p + 'embed_tokens.weight']
        cross = []
        for i in range(self.dec_layers):
            l = p + 'layers.%d.' % i
            cross.append((self.split(enc @ t[l + 'encoder_attn.k_proj.weight'].T), self.split(enc @ t[l + 'encoder_attn.v_proj.weight'].T)))
        keys = [None] * self.dec_layers; vals = [None] * self.dec_layers
        out = []; tok = self.bos; logps = []
        for step in range(most):
            h = E[tok][None, :].copy()
            for i in range(self.dec_layers):
                l = p + 'layers.%d.' % i
                x = layer_norm(h, t[l + 'input_layernorm.weight'])
                q = self.turn(self.split(x @ t[l + 'self_attn.q_proj.weight'].T), step)
                k = self.turn(self.split(x @ t[l + 'self_attn.k_proj.weight'].T), step)
                v = self.split(x @ t[l + 'self_attn.v_proj.weight'].T)
                keys[i] = k if keys[i] is None else np.concatenate([keys[i], k], axis=1)
                vals[i] = v if vals[i] is None else np.concatenate([vals[i], v], axis=1)
                h = h + self.join(self.attend(q, keys[i], vals[i])) @ t[l + 'self_attn.o_proj.weight'].T
                x = layer_norm(h, t[l + 'post_attention_layernorm.weight'])
                q = self.split(x @ t[l + 'encoder_attn.q_proj.weight'].T)
                h = h + self.join(self.attend(q, cross[i][0], cross[i][1])) @ t[l + 'encoder_attn.o_proj.weight'].T
                x = layer_norm(h, t[l + 'final_layernorm.weight'])
                x = x @ t[l + 'mlp.fc1.weight'].T + t[l + 'mlp.fc1.bias']
                half = x.shape[-1] // 2
                x = silu(x[:, half:]) * x[:, :half]
                h = h + x @ t[l + 'mlp.fc2.weight'].T + t[l + 'mlp.fc2.bias']
            logits = layer_norm(h, t[p + 'norm.weight'])[0] @ E.T
            tok = int(np.argmax(logits))
            lp = logits.astype(np.float64); lp = lp - lp.max(); logps.append(float(-math.log(np.exp(lp).sum())))
            if tok == self.eos: break
            out.append(tok)
        return out, logps
    def text(self, toks):
        b = b''.join(self.piece[k] for k in toks)
        s = b.decode('utf-8', errors='replace')
        return s[1:] if s.startswith(' ') else s
    def hear(self, audio):
        # (No more pieces than six and a half for each second: the model's makers' own limit,
        # against going round in circles. The first of them is the start mark.)
        most = int(len(audio) * 6.5 / 16000) - 1
        if len(audio) < 127 + 64 * 9 or most < 1: return '', []
        toks, logps = self.decode(self.encode(audio), most)
        return self.text(toks), logps

def sound(path):
    if path.endswith('.raw'): raw = open(path, 'rb').read()
    else: raw = subprocess.run(['ffmpeg', '-v', 'error', '-i', path, '-f', 's16le', '-ac', '1', '-ar', '16000', '-'], capture_output=True).stdout
    return np.frombuffer(raw, dtype='<i2').astype(np.float32) / 32768.0

def plain(s):
    s = s.lower().replace('’', "'")
    s = re.sub(r"[^a-z0-9' ]", ' ', s)
    return ' '.join(s.split())

def wrong(want, got):
    w, g = want.split(), got.split(); row = list(range(len(g) + 1))
    for i in range(1, len(w) + 1):
        new = [i]
        for j in range(1, len(g) + 1): new.append(min(row[j] + 1, new[j - 1] + 1, row[j - 1] + (w[i - 1] != g[j - 1])))
        row = new
    return row[len(g)], len(w)

if __name__ == '__main__':
    m = Moon(sys.argv[1], '--halves' in sys.argv); a = [x for x in sys.argv[2:] if x != '--halves']
    if a and a[0] == '--wer':
        folder, many = a[1], int(a[2]); loud = '--loud' in a
        words_out = a[a.index('--words') + 1] if '--words' in a else None
        flacs, said = [], {}
        for d, _, fs in sorted(os.walk(folder)):
            for f in sorted(fs):
                if f.endswith('.flac'): flacs.append(os.path.join(d, f))
                elif f.endswith('.trans.txt'):
                    for line in open(os.path.join(d, f)):
                        i, w = line.strip().split(' ', 1); said[i] = w.lower()
        flacs.sort(); step = max(len(flacs) // max(many, 1), 1); picked = flacs[::step][:many]
        E = N = 0; secs = took = 0.0; lines = []
        for p in picked:
            i = os.path.basename(p)[:-5]; x = sound(p); t0 = time.time(); got, lp = m.hear(x); took += time.time() - t0; secs += len(x) / 16000
            e, n = wrong(said[i], plain(got)); E += e; N += n; lines.append(i + '\t' + got)
            if loud and e: print('%s: %d wrong\n  said: %s\n  got:  %s' % (i, e, said[i], got))
        if words_out: open(words_out, 'w').write('\n'.join(lines) + '\n')
        print('%.0f s of speech: %d of %d words wrong (%.2f%%); %.3f s of work for a second of speech' % (secs, E, N, 100.0 * E / max(N, 1), took / max(secs, 1e-9)))
    else:
        for p in a:
            x = sound(p); t0 = time.time(); got, lp = m.hear(x)
            print('%s (%.1f s, heard in %.2f s; sureness %.2f): %s' % (os.path.basename(p), len(x) / 16000, time.time() - t0, sum(lp) / max(len(lp), 1), got))
