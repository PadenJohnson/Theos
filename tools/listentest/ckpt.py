"""A PyTorch checkpoint's tensors as numpy arrays, read without PyTorch: the file is a zip
with a pickle that names each tensor's storage, shape and place, and the storages as raw
bytes beside it."""
import collections, io, pickle, zipfile
import numpy as np

KINDS = {'FloatStorage': np.float32, 'DoubleStorage': np.float64, 'HalfStorage': np.float16, 'LongStorage': np.int64, 'IntStorage': np.int32, 'ShortStorage': np.int16, 'CharStorage': np.int8, 'ByteStorage': np.uint8, 'BoolStorage': np.bool_}

class Kind:
    def __init__(self, name): self.name = name

def rebuild(storage, offset, size, stride, *rest):
    data, kind = storage
    flat = np.frombuffer(data, dtype=kind)
    if len(size) == 0:
        return flat[offset].copy()
    n = int(np.prod(size))
    # (Every tensor in a saved model is laid out plainly: check it.)
    want = []
    step = 1
    for s in reversed(size):
        want.insert(0, step); step *= s
    assert tuple(stride) == tuple(want) or n == 0, (size, stride)
    return flat[offset:offset + n].reshape(size).copy()

class Reader(pickle.Unpickler):
    def __init__(self, f, z, root):
        super().__init__(f); self.z = z; self.root = root
    def find_class(self, module, name):
        if module == 'torch._utils' and name == '_rebuild_tensor_v2': return rebuild
        if module == 'torch' and name.endswith('Storage'): return Kind(name)
        if module == 'collections' and name == 'OrderedDict': return collections.OrderedDict
        if module == 'torch._utils' and name == '_rebuild_parameter': return lambda data, *r: data
        # (Nothing else is plain data: a file that asks for more isn't read.)
        raise pickle.UnpicklingError(f'{module}.{name} is not something a checkpoint of weights needs')
    def persistent_load(self, pid):
        _, kind, key, _, _ = pid
        return (self.z.read(f'{self.root}/data/{key}'), KINDS[kind.name])

def tensors(path):
    z = zipfile.ZipFile(path)
    pkl = [n for n in z.namelist() if n.endswith('data.pkl')][0]
    root = pkl[:-len('/data.pkl')]
    return Reader(io.BytesIO(z.read(pkl)), z, root).load()

if __name__ == '__main__':
    import sys
    t = tensors(sys.argv[1])
    total = 0
    for k, v in t.items():
        total += v.size
        print(k, tuple(v.shape))
    print('in all', total)
