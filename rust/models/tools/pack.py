"""Weights in 8 bits (each output channel with its own scale) or 16-bit floats, unpacked to 32-bit floats by ordinary
Cast and Mul nodes. The runtime folds them when it loads the model, so the calculating stays as it was."""
import sys,numpy as np,onnx,os
from onnx import numpy_helper as nh, helper as h, TensorProto as T
def pack(src,dst,mode,least=1024):
    m=onnx.load(src); g=m.graph; W={}
    for i in g.initializer:
        if i.data_type==T.FLOAT: W[i.name]=('i',i)
    for n in g.node:
        if n.op_type=='Constant' and n.attribute and n.attribute[0].name=='value' and n.attribute[0].t.data_type==T.FLOAT: W[n.output[0]]=('c',n)
    use={}
    for n in g.node:
        for k,x in enumerate(n.input):
            if x in W: use.setdefault(x,[]).append((n,k))
    new=[];drop=[];before=after=0
    for name,us in use.items():
        kind,o=W[name]; a=nh.to_array(o if kind=='i' else o.attribute[0].t)
        if a.size<least: continue
        n,k=us[0]
        # the axis that keeps its own scale: a kernel's outputs, a matrix's columns
        axis=None
        if n.op_type in('Conv',) and k==1: axis=0
        elif n.op_type=='ConvTranspose' and k==1: axis=1
        elif n.op_type=='MatMul' and a.ndim==2: axis=1 if k==1 else 0
        elif n.op_type=='Gemm' and a.ndim==2: axis=0 if any(x.name=='transB' and x.i for x in n.attribute) else 1
        before+=a.nbytes
        if mode=='w8' and axis is not None:
            ax=tuple(d for d in range(a.ndim) if d!=axis); s=np.abs(a).max(axis=ax,keepdims=True)/127; s[s==0]=1
            q=np.clip(np.rint(a/s),-127,127).astype(np.int8); s=s.astype(np.float32)
            g.initializer.extend([nh.from_array(q,name+'__q'),nh.from_array(s,name+'__s')])
            new+=[h.make_node('Cast',[name+'__q'],[name+'__f'],to=T.FLOAT,name=name+'__cast'),h.make_node('Mul',[name+'__f',name+'__s'],[name],name=name+'__mul')]; after+=q.nbytes+s.nbytes
        else:
            q=a.astype(np.float16)
            if not np.isfinite(q).all(): continue
            g.initializer.append(nh.from_array(q,name+'__h')); new.append(h.make_node('Cast',[name+'__h'],[name],to=T.FLOAT,name=name+'__cast')); after+=q.nbytes
        drop.append((kind,o))
    for kind,o in drop: (g.initializer if kind=='i' else g.node).remove(o)
    old=list(g.node); del g.node[:]; g.node.extend(new+old)
    onnx.checker.check_model(m); onnx.save(m,dst); print(os.path.basename(dst),round(os.path.getsize(src)/1e6,1),'->',round(os.path.getsize(dst)/1e6,1),'MB')
if __name__=='__main__': pack(*sys.argv[1:4])
