"""American spelling for the text in the golden files.

The files are written from PlotTracer 2 (TypeScript), whose screen text was British; PlotTracer 3 says the same in
American. Run after writing them again: python3 rust/golden/american.py. Only text a person reads is changed: names kept in
files, such as colourTolerance, stay, and so do whole exported files (their column names are a format)."""

import json
import re

W=[('colour','color'),('centred','centered'),('centre','center'),('centring','centering'),('grey','gray'),('labelled','labeled'),('labelling','labeling'),('behaviour','behavior'),('neighbour','neighbor'),('favour','favor'),('recognis','recogniz'),('organis','organiz'),('normalis','normaliz'),('digitis','digitiz'),('initialis','initializ'),('minimis','minimiz'),('maximis','maximiz'),('summaris','summariz'),('analyse','analyze'),('analysing','analyzing'),('licence','license'),('catalogue','catalog'),('cancelled','canceled'),('cancelling','canceling'),('modelled','modeled'),('modelling','modeling'),('artefact','artifact'),('optimis','optimiz'),('micrometre','micrometer'),('nanometre','nanometer'),('millimetre','millimeter'),('centimetre','centimeter'),('kilometre','kilometer'),('aluminium','aluminum')]
R=re.compile(r"(?<![A-Za-z_])(un|re|dis|multi|off-|sub)?("+'|'.join(a for a,_ in W)+r")",re.I)
D=dict(W)
def word(m):
    t=m.group(2); n=D[t.lower()]
    n=n.upper() if t.isupper() else n.capitalize() if t[0].isupper() else n
    return (m.group(1) or '')+n
def prose(t):
    # no placeholders ({colour}), no camelCase or snake_case names
    out=[]
    for i,part in enumerate(re.split(r'(\{[^{}]*\})',t)):
        if i%2: out.append(part); continue
        def f(m):
            e=m.end(); rest=re.match(r'[A-Za-z_0-9]*',part[e:]).group(0)
            if re.search(r'[A-Z_0-9]',rest) and not m.group(2).isupper(): return m.group(0)
            return word(m)
        out.append(R.sub(f,part))
    s=''.join(out)
    return s
def shown(t): return ' ' in t.strip() or '\\u{' in t or (t[:1].isupper() and t.isalpha()) or t.endswith(':') or re.match(r'[A-Z][a-z]+=', t) is not None
STRING = re.compile(r'"((?:[^"\\]|\\.)*)"')


def american(t):
    """One string of a golden file. Text that is itself JSON (a project, the agent's tools) is gone through string by string."""
    if t[:1] in '{[':
        try:
            json.loads(t)
            return strings(t)
        except ValueError:
            pass
    # a whole exported file, or one of its column names
    if '\n' in t and ',' in t.split('\n')[0] and ', ' not in t.split('\n')[0] or re.match(r'[xy] centre', t):
        return t
    return prose(t) if shown(t) else t


def strings(s):
    def one(m):
        if not R.search(m.group(1)):
            return m.group(0)
        t = json.loads(m.group(0))
        n = american(t)
        return m.group(0) if n == t else json.dumps(n, ensure_ascii=False)
    return STRING.sub(one, s)


if __name__ == '__main__':
    import glob, os
    here = os.path.dirname(os.path.abspath(__file__))
    for p in glob.glob(os.path.join(here, 'data', '*.json')):
        s = open(p, encoding='utf-8').read()
        n = strings(s) if R.search(s) else s
        if n != s:
            open(p, 'w', encoding='utf-8').write(n)
