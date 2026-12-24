import sys,struct,json
sys.path.insert(0,'/Users/patrick/sc6531e_os/tools/debug');import e281
c=e281.connect(5); R={int(k):v for k,v in json.load(open(sys.path[0] and '/private/tmp/claude-501/s/445283818470/scratchpad/anareset.json')).items()}
d={}
for o in range(0,0x1d0,4): d[o]=struct.unpack_from('<I',c.request(13,0x82001400+o))[0]
json.dump(d,open('/private/tmp/claude-501/s/445283818470/scratchpad/anadump.json','w'))
for o,v in d.items():
    n,r=R.get(o,('?',0))
    if v!=r: print(f'{0x1400+o:x} {n:22} now {v:04x} reset {r:04x}')
