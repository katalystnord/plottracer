"""export.py WEIGHTS.pt OUT.onnx: the network as the program reads it, its weights as 16-bit floats, and how far its answers then are"""
import os, sys, numpy as np, torch, onnxruntime as rt
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
from net import Markers
from pack import pack
net = Markers(); net.load_state_dict(torch.load(sys.argv[1], map_location='cpu')); net.eval()
out = sys.argv[2]; full = out + '.f32'
torch.onnx.export(net, torch.rand(1, 3, 160, 224), full, input_names=['picture'], output_names=['markers'], dynamic_axes={'picture': {2: 'h', 3: 'w'}, 'markers': {2: 'h2', 3: 'w2'}}, opset_version=17, dynamo=False)
pack(full, out, 'f16')
x = torch.rand(1, 3, 320, 448); want = net(x).detach().numpy()
print('largest difference', np.abs(rt.InferenceSession(out, providers=['CPUExecutionProvider']).run(None, {'picture': x.numpy()})[0] - want).max())
os.remove(full)
