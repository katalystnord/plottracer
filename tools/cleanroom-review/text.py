import re,os,glob,subprocess
D=os.path.expanduser('~/.cache/pt-wpd/')
def walk(r,ext): 
    for p in glob.glob(r+'/**/*',recursive=True):
        if os.path.isfile(p) and p.endswith(ext) and not re.search(r'node_modules|\.min\.',p): yield p
S=re.compile(r'"((?:\\.|[^"\\\n]){12,})"|\'((?:\\.|[^\'\\\n]){12,})\'|`([^`]{12,})`')
C=re.compile(r'//+!?([^\n]*)|/\*(.*?)\*/',re.S)
def strs(t): return {re.sub(r'\s+',' ',next(g for g in m.groups() if g)).strip().lower() for m in S.finditer(t)}
def words(t): return re.findall(r"[a-z0-9']+",re.sub(r'\n\s*\*',' ',t.lower()))
def sh(w,k=8): return {' '.join(w[i:i+k]) for i in range(len(w)-k+1)}
ws=set();wc=set();wt=set()
for v in ('v4.7','HEAD'):
    for p in walk(D+v,('.js','.html','.ts')):
        t=open(p,errors='replace').read(); ws|=strs(t)
        for m in C.finditer(t): wc|=sh(words(m.group(1) or m.group(2) or ''))
        if p.endswith('.html'): wt|=sh(words(re.sub('<[^>]+>',' ',t)),7)
fs=subprocess.run("git ls-files core algorithms engine ui rust/crates | grep -vE '__tests__|/tests/|golden'",shell=True,capture_output=True,text=True).stdout.split('\n')
A={};B={}
for p in fs:
    if not re.search(r'\.(ts|tsx|cjs|rs|html)$',p): continue
    t=open(p,errors='replace').read()
    for s in strs(t)&ws: A.setdefault(s,[]).append(os.path.basename(p))
    for m in C.finditer(t):
        for s in sh(words(m.group(1) or m.group(2) or ''))&(wc|wt): B.setdefault(s,[]).append(os.path.basename(p))
print('shared strings of 12+ characters:',len(A))
for s,p in sorted(A.items()): print('  ',s[:100],'|',sorted(set(p))[:3])
print('shared 8-word runs in comments:',len(B)); 
for s,p in list(B.items())[:25]: print('  ',s,'|',sorted(set(p))[:3])
M=open('MANUAL.md').read()+open('README.md').read(); mm=sh(words(M))
tex=set()
for p in walk(D+'v4.7',('.tex','.md','.html')): tex|=sh(words(open(p,errors='replace').read()))
print('manual/readme 8-word runs shared:',sorted(mm&tex)[:12])
