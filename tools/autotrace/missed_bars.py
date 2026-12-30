"""Why a published bar was missed: whether the model saw it, and whether its color was a series. Run in a folder with rec/NAME.reading.json from `plottracer read --record`."""
import json,glob,os,collections,numpy as np
from PIL import Image
C=os.path.expanduser('~/code/plottracer-benchmarks/work/ICPR2022_CHARTINFO_UB_UNITEC_PMC_TEST_v2.1/')
def iou(p,q):
    w=min(p[2],q[2])-max(p[0],q[0]); h=min(p[3],q[3])-max(p[1],q[1]); return 0 if w<=0 or h<=0 else w*h/((p[2]-p[0])*(p[3]-p[1])+(q[2]-q[0])*(q[3]-q[1])-w*h)
T=collections.Counter(); F=collections.defaultdict(collections.Counter); cl=collections.Counter()
for l in sorted(glob.glob('rec/*.reading.json')):
    n=os.path.basename(l)[:-13]; f=glob.glob(C+'final_full_GT/*/annotations_JSON/'+n+'.json')[0]; d=json.load(open(f)); r=json.load(open(l)); W=lambda k:[s['what'] for s in r['steps'] if s['step']==k]
    if not W('recorded') or not W('series to read') or not W('parts of the figure'): print('skipped',n); continue
    im=np.asarray(Image.open(glob.glob(C+'chart_images/'+f.split('/')[-3]+'/images/'+n+'.*')[0]).convert('RGB')).astype(int)
    det=[(tuple(p['box'][k] for k in('x0','y0','x1','y1')),p['score']) for p in W('parts of the figure')[0] if p['cls']=='bar']; cl.update(p['cls'] for p in W('parts of the figure')[0])
    cols=[e['color'] for e in W('series to read')[-1]['entries']]; hz='horizontal' in d['task1']['output']['chart_type']; a=W('axes')[-1]['data_area']; R=[]
    for s in W('recorded')[-1]:
        p=s['points']; R+=[(min(p[i][0],p[i+1][0]),min(p[i][1],p[i+1][1]),max(p[i][0],p[i+1][0])+1,max(p[i][1],p[i+1][1])+1) for i in range(0,len(p)-1,2)]
    for b in d['task6']['output']['visual elements']['bars']:
        q=(b['x0'],b['y0'],b['x0']+b['width'],b['y0']+b['height'])
        if max([iou(q,x) for x in R],default=0)>.6: T['found']+=1; continue
        if (b['width'] if hz else b['height'])<4: T['tiny']+=1; continue
        s=max([p for x,p in det if iou(q,x)>.5],default=0)
        px=im[int(q[1])+2:max(int(q[1])+3,int(q[3])-1),int(q[0])+2:max(int(q[0])+3,int(q[2])-1)].reshape(-1,3); m=np.median(px,0); near=min(abs(m-np.array(c)).max() for c in cols) if cols else 999
        cy=(q[1]+q[3])/2;cx=(q[0]+q[2])/2; out=not(a['x']<=cx<=a['x']+a['width'] and a['y']<=cy<=a['y']+a['height'])
        k='center outside the area' if out else ('model saw it' if s>=.5 else 'model unsure (.2-.5)' if s>.2 else 'model did not see it')+(', its color is a series' if near<=30 else ', its color is in no series')
        T[k]+=1; F[k][n]+=1
for k,v in T.most_common(): print(v,k,dict(F[k]))
print(cl)
