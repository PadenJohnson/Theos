#!/usr/bin/env python3
"""The recogniser worked out plainly (numpy, no PyTorch), from the model's own description and
weights: what Theos's own has to give. Sound -> 80 mel features every 10 ms -> 23 blocks of
1-D convolutions -> a word piece (or nothing) for every 80 ms -> words.
  ref.py MODEL_FOLDER FILE.flac|.wav ...        what's said in each
  ref.py MODEL_FOLDER --wer LIBRISPEECH_FOLDER [HOW_MANY]   word errors against the transcripts"""
import os, re, subprocess, sys, time
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ckpt import tensors

def audio(path):
    """16 kHz, one channel, numbers from -1 to 1."""
    raw = subprocess.run(['ffmpeg', '-v', 'error', '-i', path, '-f', 's16le', '-ac', '1', '-ar', '16000', '-'], capture_output=True).stdout
    return np.frombuffer(raw, dtype=np.int16).astype(np.float32) / 32768.0

class Model:
    def __init__(self, folder):
        self.t = tensors(folder + '/model_weights.ckpt')
        self.vocab = open(folder + '/vocab.txt', encoding='utf-8').read().split('\n')
        while self.vocab and self.vocab[-1] == '':
            self.vocab.pop()
        y = open(folder + '/model_config.yaml').read()
        enc = y[y.find('encoder:'):y.find('decoder:')]
        self.blocks = []
        for part in enc.split('- filters: ')[1:]:
            g = lambda key, d=None: (re.search(key + r':\s*(?:-\s*)?([\w.-]+)', part) or [None, d])[1]
            b = dict(filters=int(part.split()[0]), repeat=int(g('repeat')), kernel=int(g('kernel')), stride=int(g('stride')), dilation=int(g('dilation')),
                     residual=g('residual') == 'true', separable=g('separable') == 'true', se=g('se', 'false') == 'true',
                     stride_last=g('stride_last', 'false') == 'true', residual_mode=g('residual_mode', 'add'))
            assert b['separable'] and b['dilation'] == 1 and b['se']
            assert b['stride'] == 1 or (b['stride_last'] and (not b['residual'] or b['residual_mode'] == 'stride_add')), b
            self.blocks.append(b)
        pre = y[y.find('preprocessor:'):y.find('spec_augment:')]
        num = lambda key: float(re.search(key + r':\s*([\d.e+-]+)', pre)[1])
        self.rate, self.n_fft = int(num('sample_rate')), int(num('n_fft'))
        self.win, self.hop = int(round(num('window_size') * self.rate)), int(round(num('window_stride') * self.rate))
        w = self.t['preprocessor.featurizer.window']
        assert len(w) == self.win
        self.window = np.zeros(self.n_fft, np.float32)
        left = (self.n_fft - self.win) // 2
        self.window[left:left + self.win] = w
        self.fb = self.t['preprocessor.featurizer.fb'][0]

    def features(self, x):
        x = np.concatenate([x[:1], x[1:] - 0.97 * x[:-1]]).astype(np.float32)
        frames = 1 + len(x) // self.hop
        xp = np.pad(x, (self.n_fft // 2, self.n_fft // 2), mode='reflect')
        cut = np.lib.stride_tricks.sliding_window_view(xp, self.n_fft)[::self.hop][:frames]
        spec = np.fft.rfft(cut * self.window, axis=1)
        power = (spec.real ** 2 + spec.imag ** 2).astype(np.float32)
        mel = np.log(power @ self.fb.T + 2.0 ** -24)
        mean = mel.mean(axis=0)
        std = mel.std(axis=0, ddof=1) + 1e-5
        return ((mel - mean) / std).T.astype(np.float32)

    def bn(self, x, name):
        t = self.t
        scale = t[name + '.weight'] / np.sqrt(t[name + '.running_var'] + 1e-3)
        return x * scale[:, None] + (t[name + '.bias'] - t[name + '.running_mean'] * scale)[:, None]

    @staticmethod
    def depthwise(x, w, stride):
        k = w.shape[2]
        p = (k - 1) // 2
        xp = np.pad(x, ((0, 0), (p, p)))
        cut = np.lib.stride_tricks.sliding_window_view(xp, k, axis=1)[:, ::stride]
        return np.einsum('ctk,ck->ct', cut, w[:, 0, :], optimize=True)

    def encoder(self, x, keep=None):
        t = self.t
        for i, b in enumerate(self.blocks):
            pre = f'encoder.encoder.{i}.'
            out = x
            for r in range(b['repeat']):
                last = r == b['repeat'] - 1
                out = self.depthwise(out, t[pre + f'mconv.{5 * r}.conv.weight'], b['stride'] if last else 1)
                out = t[pre + f'mconv.{5 * r + 1}.conv.weight'][:, :, 0] @ out
                out = self.bn(out, pre + f'mconv.{5 * r + 2}')
                if not last:
                    out = np.maximum(out, 0)
            se = pre + f"mconv.{5 * (b['repeat'] - 1) + 3}.fc"
            y = np.maximum(t[se + '.0.weight'] @ out.mean(axis=1), 0)
            y = t[se + '.2.weight'] @ y
            out = out * (1.0 / (1.0 + np.exp(-y)))[:, None]
            if b['residual']:
                res = t[pre + 'res.0.0.conv.weight'][:, :, 0] @ x[:, ::b['stride']]
                out = out + self.bn(res, pre + 'res.0.1')
            x = np.maximum(out, 0).astype(np.float32)
            if keep is not None:
                keep.append(x)
        return x

    def logits(self, sound, keep=None):
        x = self.encoder(self.features(sound), keep)
        return self.t['decoder.decoder_layers.0.weight'][:, :, 0] @ x + self.t['decoder.decoder_layers.0.bias'][:, None]

    def words(self, logits):
        best = logits.argmax(axis=0)
        blank = logits.shape[0] - 1
        out, before = [], blank
        for b in best:
            # (Nothing for the marks the word pieces came with: "[CLS]" before and "[SEP]" after.)
            if b != before and b != blank and not self.vocab[b].startswith('['):
                out.append(self.vocab[b])
            before = b
        # (A word piece that begins "##" goes straight on from the one before; an apostrophe
        # is a piece of its own and belongs to the words on both its sides: "it ' s" is "it's".)
        return ' '.join(out).replace(' ##', '').replace(" ' ", "'").strip()

    def hear(self, path):
        return self.words(self.logits(audio(path)))

def errors(want, got):
    """How many words have to be changed, added or left out to make `got` of `want`."""
    w, g = want.split(), got.split()
    row = list(range(len(g) + 1))
    for i in range(1, len(w) + 1):
        new = [i]
        for j in range(1, len(g) + 1):
            new.append(min(row[j] + 1, new[j - 1] + 1, row[j - 1] + (w[i - 1] != g[j - 1])))
        row = new
    return row[-1], len(w)

def main():
    m = Model(sys.argv[1])
    if sys.argv[2] == '--wer':
        folder, many = sys.argv[3], int(sys.argv[4]) if len(sys.argv) > 4 else 100
        said = {}
        files = []
        for root, _, names in sorted(os.walk(folder)):
            for n in sorted(names):
                if n.endswith('.trans.txt'):
                    for line in open(os.path.join(root, n)):
                        k, _, words = line.strip().partition(' ')
                        said[k] = words.lower()
                elif n.endswith('.flac'):
                    files.append(os.path.join(root, n))
        # (Spread over the speakers: every so-manieth file.)
        files = files[::max(len(files) // many, 1)][:many]
        wrong = total = 0
        seconds = took = 0.0
        for f in files:
            sound = audio(f)
            t0 = time.time()
            got = m.words(m.logits(sound))
            took += time.time() - t0
            seconds += len(sound) / 16000.0
            if '--words' in sys.argv:
                with open(os.path.expanduser('~/.cache/theos-listen/ref-words.txt'), 'a') as w:
                    w.write(os.path.basename(f)[:-5] + '\t' + got + '\n')
            e, n = errors(said[os.path.basename(f)[:-5]], got)
            wrong += e
            total += n
            if e and '--loud' in sys.argv:
                print(f'{os.path.basename(f)}: {e} wrong\n  said: {said[os.path.basename(f)[:-5]]}\n  got:  {got}')
        print(f'{len(files)} files, {seconds:.0f} s of speech: {wrong} of {total} words wrong ({100.0 * wrong / max(total, 1):.2f}%); {took / max(seconds, 1e-9):.3f} s of work for a second of speech')
    else:
        for f in sys.argv[2:]:
            print(f'{os.path.basename(f)}: {m.hear(f)}')

if __name__ == '__main__':
    main()
