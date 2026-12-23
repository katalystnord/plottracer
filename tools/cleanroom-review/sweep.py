import re,sys,os,glob,collections,json
D=os.path.expanduser('~/.cache/pt-wpd/')
TOK=re.compile(r'''(?P<c>//[^\n]*|/\*.*?\*/)|(?P<s>r?\#*"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\\n])*'|`(?:\\.|[^`\\])*`)|(?P<n>\b\d[\w.]*)|(?P<i>[A-Za-z_$][\w$]*)|(?P<o>[=!<>]==?|&&|\|\||[-+*/%]=|[-+*/%<>=!?:.,()\[\]{}|&^~])''',re.S)
DROP=set('let const var mut pub fn function return new static async await export default import from crate super use mod impl struct enum dyn ref move where as in of this self Self Math js unwrap clone iter collect borrow to_string into f64 usize i32 u8 u32 bool str String Vec Option Some None Ok Err null undefined true false'.split())
KEEP=set('if else for while switch case break continue try catch throw match loop'.split())
def norm(x): return x.replace('_','').replace('$','').lower()
def toks(path,rust):
    t=open(path,encoding='utf8',errors='replace').read()
    if rust:
        k=t.find('#[cfg(test)]\nmod tests'); t=t[:k] if k>0 else t
        t=re.sub(r"'([a-z_]+)\b(?!')",' ',t)
    shape=[];names=[];ps=[];pn=[]
    for m in TOK.finditer(t):
        g=m.lastgroup;v=m.group()
        if g=='c':continue
        ln=t.count('\n',0,m.start()) if False else m.start()
        if g=='i':
            if v in DROP: continue
            if v in KEEP: shape.append(v);ps.append(ln);continue
            shape.append('I');ps.append(ln);names.append(norm(v));pn.append(ln)
        elif g=='n':shape.append('N');ps.append(ln)
        elif g=='s':shape.append('S');ps.append(ln)
        else:
            if v in '{}&?:': continue
            v={'===':'==','!==':'!='}.get(v,v); shape.append(v);ps.append(ln)
    return t,shape,ps,names,pn
def index(files,which,K):
    ix=collections.defaultdict(list)
    for fi,f in enumerate(files):
        s=f[1][1 if which=='shape' else 3]
        for i in range(len(s)-K+1): 
            k=tuple(s[i:i+K]); 
            if len(set(k))>3: ix[k].append((fi,i))
    return ix
def best(a,files,ix,which,K,cap=300):
    w=1 if which=='shape' else 3
    s=a[w];hit=0;b=(0,0,0,0);seen=set();n=max(1,len(s)-K+1)
    for i in range(len(s)-K+1):
        L=ix.get(tuple(s[i:i+K]))
        if not L: continue
        hit+=1
        for fi,j in L[:cap]:
            d=(fi,i-j)
            o=files[fi][1][w]
            if i and j and s[i-1]==o[j-1]: continue
            l=K
            while i+l<len(s) and j+l<len(o) and s[i+l]==o[j+l]: l+=1
            if l>b[0]: b=(l,fi,i,j)
    return hit/n,b
def load(paths,rust=False): return [(p,toks(p,rust)) for p in paths]
wpd=[]
for v in ('v4.7','HEAD'):
    for p in glob.glob(D+v+'/**/*.js',recursive=True):
        if re.search(r'node_modules|/tests?/|\.min\.|thirdparty|third_party|karma|playwright|/lib/|numeric|tarball',p): continue
        wpd.append(p)
W=load(wpd); print(len(W),'reference files',file=sys.stderr)
KS,KN=14,5
IS=index(W,'shape',KS); IN=index(W,'names',KN)
def snip(t,ps,i,l): 
    e=ps[i+l] if i+l<len(ps) else len(t); return re.sub(r'\s+',' ',t[ps[i]:e])[:260]
sets={'old TS (derived, control)':(sorted(glob.glob(D+'old-ts/core__*')+glob.glob(D+'old-ts/algorithms__*')),False),
 'today TS':(sorted(glob.glob(D+'ours-ts/*.js')),False),
 'Rust':(sorted(p for p in glob.glob('rust/crates/*/src/**/*.rs',recursive=True)),True)}
out=[]
for name,(ps,rust) in sets.items():
    for p,a in load(ps,rust):
        sh,(l,fi,i,j)=best(a,W,IS,'shape',KS); nh,(m,gi,x,y)=best(a,W,IN,'names',KN)
        o=W[fi][1];q=W[gi][1]
        out.append(dict(set=name,file=p,n=len(a[1]),shape=round(sh,3),run=l,wfile=W[fi][0][len(D):],ours=snip(a[0],a[2],i,l) if l else '',theirs=snip(o[0],o[2],j,l) if l else '',names=round(nh,3),nrun=m,nfile=W[gi][0][len(D):],nours=' '.join(a[3][x:x+m][:40])))
json.dump(out,open(D+'sweep.json','w'))
