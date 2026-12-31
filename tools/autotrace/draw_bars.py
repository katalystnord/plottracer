"""One plain bar chart, and the same with ONE thing changed. bars.py OUT N : N random charts to a case, with the truth beside each."""
import sys,json,random,os
import numpy as np, matplotlib; matplotlib.use('Agg'); import matplotlib.pyplot as plt
OUT,N=sys.argv[1],int(sys.argv[2]); os.makedirs(OUT,exist_ok=True)
WORDS='Control Sham Vehicle Low High Saline Wild Mutant Liver Kidney Heart Lung Brain Spleen Muscle Bone Colon Skin'.split()
LONG=['No treatment at all','Treated with saline','Low dose, two weeks','High dose, two weeks','Withdrawn from study','Lost to follow up','Transferred elsewhere']
SER=['Male','Female','Placebo','Drug A','2019','2020']
COL=['#1f77b4','#ff7f0e','#2ca02c','#d62728','#9467bd','#8c564b']
CASES='''plain grid horizontal two three four stacked stacked_h touching thin many_30 numbers_above numbers_inside numbers_only errors errors_two
negative negative_all from_40 log hatched outlined white_bars gray_shades each_color slanted_names long_names no_frame gradient zero_bar small jpeg dark legend_inside bar3d group_names'''.split()
def draw(case,i):
    r=random.Random(f'{case}{i}'); n=r.randint(4,8); k=1
    if case=='many_30': n=30
    if case in('two','errors_two','legend_inside','hatched','gray_shades','numbers_two'): k=2
    if case in('three','stacked','stacked_h'): k=3
    if case=='four': k=4; n=r.randint(3,5)
    names=r.sample(LONG,min(n,7)) if case=='long_names' else r.sample(WORDS,min(n,18)) if n<=18 else [str(j+1) for j in range(n)]
    n=len(names); top=r.choice([1,8,50,100,900])
    V=[[round(r.uniform(.12,1)*top,3 if top<2 else 1) for _ in range(n)] for _ in range(k)]
    if case=='negative': V=[[v*(1 if r.random()<.55 else -1) for v in s] for s in V]; V[0][0]=abs(V[0][0]); V[0][1]=-abs(V[0][1])
    if case=='negative_all': V=[[-v for v in s] for s in V]
    if case=='from_40': V=[[round(top*r.uniform(.5,1),3) for _ in s] for s in V]
    if case=='log': V=[[round(10**r.uniform(.3,4),2) for _ in s] for s in V]
    if case=='zero_bar': V[0][r.randrange(1,n)]=0
    size={'small':(3,2.2),'many_30':(9,4),'long_names':(9,5)}.get(case,(6.4,4.4)); 
    if case=='dark': plt.style.use('dark_background')
    else: plt.style.use('default')
    fig,ax=plt.subplots(figsize=size); hz=case in('horizontal','stacked_h'); x=np.arange(n); st=case.startswith('stacked')
    w={'touching':1,'thin':.15}.get(case,.6 if k==1 or st else .8/k); base=np.zeros(n)
    c=COL[:]; r.shuffle(c)
    if case=='gray_shades': c=['#333333','#aaaaaa']
    for s in range(k):
        v=np.array(V[s]); p=x if k==1 or st else x+(s-(k-1)/2)*w
        kw=dict(color=c[s],label=SER[s])
        if case=='hatched': kw=dict(facecolor='white',edgecolor='black',hatch=['///','...'][s],label=SER[s])
        if case=='outlined': kw.update(edgecolor='black',linewidth=1.2)
        if case=='white_bars': kw=dict(facecolor='white',edgecolor='black',label=SER[s])
        if case=='each_color': kw=dict(color=[COL[j%6] for j in range(n)])
        if case=='touching': kw.update(edgecolor='white' if i%2 else c[s])
        if case.startswith('errors'): kw.update(yerr=v*np.array([r.uniform(.05,.15) for _ in v]),capsize=3)
        if case=='gradient':
            ax.set_xlim(-.6,n-.4); ax.set_ylim(0,max(v)*1.1)
            for a,b in zip(p,v): ax.imshow(np.linspace(1,.2,64)[:,None],cmap='Blues',vmin=0,vmax=1,extent=(a-w/2,a+w/2,0,b),aspect='auto',zorder=2)
            continue
        if case=='bar3d':
            d=.12; h=max(v)*.05
            for a,b in zip(p,v):
                ax.fill([a-w/2,a+w/2,a+w/2+d,a-w/2+d],[b,b,b+h,b+h],color='#7fb3dd',ec='k',lw=.4); ax.fill([a+w/2,a+w/2+d,a+w/2+d,a+w/2],[0,h,b+h,b],color='#125080',ec='k',lw=.4)
        b=(ax.barh(p,v,w,left=base,**kw) if hz else ax.bar(p,v,w,bottom=base,**kw))
        if case in('numbers_above','numbers_only'): ax.bar_label(b,fmt='%g',padding=2)
        if case=='numbers_inside': ax.bar_label(b,fmt='%g',label_type='center',color='white')
        if st: base=base+v
    (ax.set_yticks if hz else ax.set_xticks)(x); L=(ax.set_yticklabels if hz else ax.set_xticklabels)
    L(names,**({'rotation':45,'ha':'right'} if case=='slanted_names' else {'rotation':30,'ha':'right'} if case=='long_names' else {'fontsize':6} if case=='small' else {'fontsize':8}))
    if case=='from_40': ax.set_ylim(top*.4,top*1.05)
    if case=='log': ax.set_yscale('log'); ax.set_ylim(1,2e4)
    if case in('negative','negative_all'): ax.axhline(0,color='k',lw=.8)
    if case=='grid': ax.grid(axis='y'); ax.set_axisbelow(True)
    if case=='no_frame': [ax.spines[q].set_visible(False) for q in('top','right','left')]
    if case=='numbers_only': ax.set_yticks([]); [ax.spines[q].set_visible(False) for q in('top','right','left')]
    if case=='group_names':
        ax.set_xlabel('Group'); [ax.text(q,-.17,t,transform=ax.transAxes,ha='center') for q,t in((.25,'Young'),(.75,'Old'))]
    if k>1:
        if case!='legend_inside': (ax.set_xlim if hz else ax.set_ylim)(0,(ax.get_xlim() if hz else ax.get_ylim())[1]*1.3)
        ax.legend(loc='upper right' if case!='legend_inside' else 'best',ncol=1 if case=='legend_inside' else k,fontsize=8)
    (ax.set_xlabel if hz else ax.set_ylabel)('Response (%)' if top==100 else 'Response (a.u.)')
    fig.tight_layout(); f=f'{OUT}/{case}-{i}.'+('jpg' if case=='jpeg' else 'png')
    fig.savefig(f,dpi=100,**({'pil_kwargs':{'quality':35}} if case=='jpeg' else {})); plt.close(fig)
    json.dump(dict(names=names,series=SER[:k],values=V,log=case=='log',stacked=st),open(f'{OUT}/{case}-{i}.truth','w'))
for c in CASES:
    for i in range(N): draw(c,i)
print(len(CASES)*N)
