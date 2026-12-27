#!/usr/bin/env python3
"""The file Theos listens with, made from a speech network as its makers publish it. Two
kinds: one of NVIDIA NeMo's Citrinet family (the `.nemo` file unpacked: model_config.yaml,
model_weights.ckpt, vocab.txt), which says for each moment the piece of a word that's
likeliest; and Moonshine, by Useful Sensors (model.safetensors, config.json and
tokenizer.json, as on Hugging Face), which reads a sound whole and writes its words, with
their capitals and marks. Which it is, is told by what's in the folder.

    make-listening.py MODEL_FOLDER OUT.listen [WHOSE]

WHOSE: whose network it is and under what licence, for the file's first line after its head
("from ..."): it travels with the file.

What's in the file (`src/parts/listen.bravo` reads it): a first line "theos listening 1 N",
N being how many bytes the lines at its head are; those lines (how sound is cut into
features, each block of the network, the word pieces); then the network's numbers, two bytes
each, in the order the part takes them: the window, the mel filters, each block's taps,
weights and biases, and the last table. Each layer's normalising (four numbers a channel)
is worked into the weights before it and a bias, which is the same sum done once here.

A Moonshine's file (`src/parts/moonshine.bravo` reads it) is the same in outline: a first
line "theos listening 2 N", the head's lines (its sizes; `pieces B`, how many bytes the
table of word pieces is), the table (each piece a byte saying how long it is, then its
bytes: a space where the makers write the mark for one, nothing for a piece that isn't
words), then the numbers, two bytes each, in the order the part takes them.

Needs numpy, and nothing else: the checkpoint is read without PyTorch (ckpt.py, beside this),
and a .safetensors file is plain numbers with a list of where each lies.
"""
import os, re, sys
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ckpt import tensors

def safetensors(path):
    """A .safetensors file's numbers by name."""
    import json, struct
    with open(path, 'rb') as f:
        n = struct.unpack('<Q', f.read(8))[0]
        head = json.loads(f.read(n))
    data = np.fromfile(path, dtype=np.uint8)
    out = {}
    for name, v in head.items():
        if name == '__metadata__':
            continue
        assert v['dtype'] == 'F32', (name, v['dtype'])
        a, b = v['data_offsets']
        out[name] = np.frombuffer(data[8 + n + a:8 + n + b].tobytes(), dtype='<f4').reshape(v['shape'])
    return out

def written(out_path, kind, head, between, numbers):
    """The file: its first line (how long the head is, itself counted), the head, what lies
    between it and the numbers, and the numbers two bytes each."""
    body = '\n'.join(head) + '\n'
    first = ''
    for _ in range(3):
        first = f'theos listening {kind} {len((first + body).encode("utf-8"))}\n'
    text = (first + body).encode('utf-8')
    assert int(first.split()[3]) == len(text)
    biggest = max(float(np.abs(n).max()) for n in numbers)
    assert biggest < 60000, ('a number too big for two bytes', biggest)
    halves = [np.asarray(n, dtype=np.float32).astype('<f2') for n in numbers]
    worst = max(float(np.abs(h.astype(np.float32) - np.asarray(n, np.float32)).max()) for h, n in zip(halves, numbers))
    with open(out_path, 'wb') as f:
        f.write(text)
        f.write(between)
        for h in halves:
            f.write(h.tobytes())
    count = sum(h.size for h in halves)
    print(f'{out_path}: {os.path.getsize(out_path)} bytes: {len(text)} of head, {count} numbers of two bytes; the biggest is {biggest:.1f}, the most one is off by is {worst:.4f}')

def moonshine(folder, out_path, whose):
    import json
    t = safetensors(folder + '/model.safetensors')
    c = json.load(open(folder + '/config.json'))
    tok = json.load(open(folder + '/tokenizer.json'))
    dim, heads, inner = c['hidden_size'], c['encoder_num_attention_heads'], c['intermediate_size']
    assert c['model_type'] == 'moonshine' and c['decoder_num_attention_heads'] == heads and dim % heads == 0
    assert c['encoder_hidden_act'] == 'gelu' and c['decoder_hidden_act'] == 'silu' and not c['attention_bias']
    rotary = int(dim // heads * c.get('partial_rotary_factor', 1.0))
    assert rotary % 2 == 0
    # The pieces of words: a space for the makers' mark for one, a byte for a piece that
    # stands for one, nothing for the pieces that aren't words (start, stop and their like).
    pieces = [b''] * c['vocab_size']
    for word, k in tok['model']['vocab'].items():
        m = re.fullmatch(r'<0x([0-9A-Fa-f]{2})>', word)
        pieces[k] = bytes([int(m[1], 16)]) if m else word.replace(chr(0x2581), ' ').encode('utf-8')
    for a in tok['added_tokens']:
        pieces[a['id']] = b''
    assert all(len(p) < 256 for p in pieces)
    table = b''.join(bytes([len(p)]) + p for p in pieces)
    e, d = 'model.encoder.', 'model.decoder.'
    numbers = [t[e + 'conv1.weight'][:, 0, :], t[e + 'groupnorm.weight'], t[e + 'groupnorm.bias']]
    for name in ('conv2', 'conv3'):
        w = t[e + name + '.weight']
        numbers += [w.reshape(w.shape[0], -1), t[e + name + '.bias']]
    assert t[e + 'conv1.weight'].shape == (dim, 1, 127) and t[e + 'conv2.weight'].shape == (2 * dim, dim, 7) and t[e + 'conv3.weight'].shape == (dim, 2 * dim, 3)
    def attention(p):
        return [t[p + x + '_proj.weight'] for x in 'qkvo']
    for i in range(c['encoder_num_hidden_layers']):
        p = e + f'layers.{i}.'
        numbers += [t[p + 'input_layernorm.weight']] + attention(p + 'self_attn.') + [t[p + 'post_attention_layernorm.weight'], t[p + 'mlp.fc1.weight'], t[p + 'mlp.fc1.bias'], t[p + 'mlp.fc2.weight'], t[p + 'mlp.fc2.bias']]
        assert t[p + 'mlp.fc1.weight'].shape == (inner, dim)
    numbers.append(t[e + 'layer_norm.weight'])
    for i in range(c['decoder_num_hidden_layers']):
        p = d + f'layers.{i}.'
        numbers += [t[p + 'input_layernorm.weight']] + attention(p + 'self_attn.') + [t[p + 'post_attention_layernorm.weight']] + attention(p + 'encoder_attn.')
        numbers += [t[p + 'final_layernorm.weight'], t[p + 'mlp.fc1.weight'], t[p + 'mlp.fc1.bias'], t[p + 'mlp.fc2.weight'], t[p + 'mlp.fc2.bias']]
        assert t[p + 'mlp.fc1.weight'].shape == (2 * inner, dim)
    numbers += [t[d + 'norm.weight'], t[d + 'embed_tokens.weight']]
    assert sum(n.size for n in numbers) == sum(v.size for v in t.values()), 'some of the network was left out'
    head = [f'from {whose}', 'rate 16000', f'dim {dim}', f'heads {heads}', f'inner {inner}', f'encoder {c["encoder_num_hidden_layers"]}', f'decoder {c["decoder_num_hidden_layers"]}',
            f'rotary {rotary}', f'theta {c.get("rope_theta", 10000.0)!r}', f'vocab {c["vocab_size"]}', f'start {c["decoder_start_token_id"]}', f'stop {c["eos_token_id"]}', 'per_second 6.5',
            f'pieces {len(table)}', 'end']
    written(out_path, 2, head, table, numbers)

def main():
    folder, out_path = sys.argv[1], sys.argv[2]
    if os.path.exists(folder + '/model.safetensors'):
        return moonshine(folder, out_path, ' '.join(sys.argv[3].split()) if len(sys.argv) > 3 else os.path.basename(folder.rstrip('/')))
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
    written(out_path, 1, head, b'', numbers)

main()
