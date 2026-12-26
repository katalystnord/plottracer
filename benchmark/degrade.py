"""Worse copies of benchmark figures, pixel for pixel in place, so the truth still holds: what a bad scan, a heavy JPEG,
a small picture made bigger and a photograph of a page do. `degrade.py DIR`, with the jobs
of score_series.py in DIR/lines.jobs and DIR/bars.jobs, writes DIR/worse/<way>/<name>.jpg and the jobs for each."""
import os,sys,json,random,io
import numpy as np
from PIL import Image,ImageFilter
from concurrent.futures import ProcessPoolExecutor
D=sys.argv[1]+'/'; out=D+'worse/'
def jpeg(im,q): b=io.BytesIO(); im.save(b,'JPEG',quality=q); return Image.open(b).convert('RGB')
def photo(im,rng):
    a=np.asarray(im.filter(ImageFilter.GaussianBlur(.8))).astype(float); h,w,_=a.shape
    gx,gy=np.meshgrid(np.linspace(-1,1,w),np.linspace(-1,1,h)); t=rng.uniform(0,2*np.pi)
    light=.82+.16*(np.cos(t)*gx+np.sin(t)*gy)           # from about 0.6 to 1 across the page
    a=a*light[...,None]*np.array([1,.97,.9])+rng.normal(0,6,a.shape)
    return jpeg(Image.fromarray(np.clip(a,0,255).astype('uint8')),70)
WAYS={'as-is':lambda im,r:im,'jpeg10':lambda im,r:jpeg(im,10),'blur':lambda im,r:im.filter(ImageFilter.GaussianBlur(1.5)),
 'half':lambda im,r:im.resize((max(1,im.width//2),max(1,im.height//2)),Image.LANCZOS).resize(im.size,Image.BICUBIC),'photo':photo}
def one(f):
    im=Image.open(f).convert('RGB'); n=os.path.basename(f); rng=np.random.default_rng(sum(n.encode()))
    for w,fn in WAYS.items(): fn(im,rng).save(f'{out}{w}/{n}','JPEG',quality=95)
if __name__=='__main__':
    J={k:[json.loads(l) for l in open(D+k+'.jobs')] for k in('lines','bars')}
    random.seed(7); J={k:random.sample(v,min(100,len(v))) for k,v in J.items()}
    for w in WAYS: os.makedirs(out+w,exist_ok=True)
    with ProcessPoolExecutor(3) as p: list(p.map(one,[j['file'] for v in J.values() for j in v]))
    for w in WAYS:
        for k,v in J.items(): open(f'{out}{w}.{k}.jobs','w').writelines(json.dumps({**j,'file':f'{out}{w}/'+os.path.basename(j['file'])})+'\n' for j in v)
