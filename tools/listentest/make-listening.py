#!/usr/bin/env python3
"""The file Theos listens with, made from a speech network of NVIDIA NeMo's Citrinet family
(the `.nemo` file unpacked: model_config.yaml, model_weights.ckpt, vocab.txt).

    make-listening.py MODEL_FOLDER OUT.listen [WHOSE]

WHOSE: whose network it is and under what licence, for the file's first line after its head
("from ..."): it travels with the file.

What's in the file (`src/parts/listen.bravo` reads it): a first line "theos listening 1 N",
N being how many bytes the lines at its head are; those lines (how sound is cut into
features, each block of the network, the word pieces); then the network's numbers, two bytes
each, in the order the part takes them: the window, the mel filters, each block's taps,
weights and biases, and the last table. Each layer's normalising (four numbers a channel)
is worked into the weights before it and a bias, which is the same sum done once here.

Needs numpy, and nothing else: the checkpoint is read without PyTorch (ckpt.py, beside this).
"""
import os, re, sys
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ckpt import tensors

def main():
    folder, out_path = sys.argv[1], sys.argv[2]
    t = tensors(folder + '/model_weights.ckpt')
    y = open(folder + '/model_config.yaml').read()
    vocab = open(folder + '/vocab.txt', encoding='utf-8').read().split('\n')
    while vocab and vocab[-1] == '':
        vocab.pop()
    pre = y[y.find('preprocessor:'):y.find('spec_augment:')]
    num = lambda key: float(re.search(key + r':\s*([\d.e+-]+)', pre)[1])
    rate, n_fft = int(num('sample_rate')), int(num('n_fft'))
    win, hop = int(round(num('window_size') * rate)), int(round(num('window_stride') * rate))
    assert 'normalize: per_feature' in pre and 'window: hann' in pre
    window = np.zeros(n_fft, np.float32)
    left = (n_fft - win) // 2
    window[left:left + win] = t['preprocessor.featurizer.window']
    fb = t['preprocessor.featurizer.fb'][0]
    name = (re.search(r'^name:\s*(\S+)', y, re.M) or [None, os.path.basename(folder.rstrip('/'))])[1]
    if len(sys.argv) > 3:
        name = ' '.join(sys.argv[3].split())
    head = [f'from {name}', f'rate {rate}', f'hop {hop}', f'fft {n_fft}', 'lean 0.97', f'mels {fb.shape[0]}', f'guard {2.0 ** -24!r}']
    numbers = [window, fb]
    def folded(weight, norm):
        """A table of weights and the normalising after it as a table and a bias."""
        scale = t[norm + '.weight'] / np.sqrt(t[norm + '.running_var'].astype(np.float64) + 1e-3)
        return weight[:, :, 0] * scale[:, None], t[norm + '.bias'] - t[norm + '.running_mean'] * scale
    enc = y[y.find('encoder:'):y.find('decoder:')]
    rows = fb.shape[0]
    for i, part in enumerate(enc.split('- filters: ')[1:]):
        g = lambda key, d=None: (re.search(key + r':\s*(?:-\s*)?([\w.-]+)', part) or [None, d])[1]
        filters, repeat, kernel, stride = int(part.split()[0]), int(g('repeat')), int(g('kernel')), int(g('stride'))
        residual = g('residual') == 'true'
        assert g('separable') == 'true' and int(g('dilation')) == 1 and g('se', 'false') == 'true' and (re.search(r'se_context_size:\s*(-?\d+)', part) or [None, '-1'])[1] == '-1', (i, 'a kind of block this does not know')
        assert stride == 1 or (g('stride_last', 'false') == 'true' and (not residual or g('residual_mode', 'add') == 'stride_add')), (i, 'a stride this does not know')
        head.append(f'block {filters} {repeat} {kernel} {stride} {int(residual)} {rows}')
        p = f'encoder.encoder.{i}.'
        rows_now = rows
        for r in range(repeat):
            taps = t[p + f'mconv.{5 * r}.conv.weight']
            assert taps.shape == (rows_now, 1, kernel), taps.shape
            w, b = folded(t[p + f'mconv.{5 * r + 1}.conv.weight'], p + f'mconv.{5 * r + 2}')
            assert w.shape == (filters, rows_now)
            numbers += [taps[:, 0, :], w, b]
            rows_now = filters
        se = p + f'mconv.{5 * (repeat - 1) + 3}.fc'
        assert t[se + '.0.weight'].shape == (filters // 8, filters) and t[se + '.2.weight'].shape == (filters, filters // 8)
        numbers += [t[se + '.0.weight'], t[se + '.2.weight']]
        if residual:
            w, b = folded(t[p + 'res.0.0.conv.weight'], p + 'res.0.1')
            assert w.shape == (filters, rows)
            numbers += [w, b]
        rows = filters
    last = t['decoder.decoder_layers.0.weight'][:, :, 0]
    assert last.shape == (len(vocab) + 1, rows)
    head.append(f'classes {last.shape[0]}')
    numbers += [last, t['decoder.decoder_layers.0.bias']]
    for piece in vocab:
        assert '\n' not in piece and piece != ''
        head.append(f'piece {piece}')
    head.append('end')
    body = '\n'.join(head) + '\n'
    # (The first line says how long the head is, itself counted: two tries settle it.)
    first = ''
    for _ in range(3):
        first = f'theos listening 1 {len((first + body).encode("utf-8"))}\n'
    text = (first + body).encode('utf-8')
    assert int(first.split()[3]) == len(text)
    biggest = max(float(np.abs(n).max()) for n in numbers)
    assert biggest < 60000, ('a number too big for two bytes', biggest)
    halves = [np.asarray(n, dtype=np.float32).astype('<f2') for n in numbers]
    worst = max(float(np.abs(h.astype(np.float32) - np.asarray(n, np.float32)).max()) for h, n in zip(halves, numbers))
    with open(out_path, 'wb') as f:
        f.write(text)
        for h in halves:
            f.write(h.tobytes())
    count = sum(h.size for h in halves)
    print(f'{out_path}: {os.path.getsize(out_path)} bytes: {len(text)} of head, {count} numbers of two bytes; the biggest is {biggest:.1f}, the most one is off by is {worst:.2g}')

main()
