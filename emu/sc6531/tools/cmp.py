import sys,re
a=[l for l in open(sys.argv[1]).read().splitlines() if re.match(r'^[0-9a-f]{8}: ',l)]
b=open(sys.argv[2]).read().splitlines()
def norm(l):
    p=l.split(': ',1); rest=p[1].split(' ',1)[1]
    return p[0]+' '+rest
out=[];skip=False
for l in a:
    if skip: skip=False; continue
    p=l.split(': ',1); op=p[1].split(' ',1)[0]
    if len(op)==4 and (int(op,16)&0xf800)==0xf000: skip=True
    out.append(l)
n=0
for i,(x,y) in enumerate(zip(out,b)):
    if norm(x)!=norm(y):
        print('diverge at',i); print('RUST',out[i-1]);print('RUST',x);print('UNI ',b[i-1]);print('UNI ',y); break
else: print('identical',len(out),len(b))
