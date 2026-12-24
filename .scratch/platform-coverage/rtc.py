import sys,struct;sys.path.insert(0,'/Users/patrick/sc6531e_os/tools/debug');import e281
c=e281.connect(5)
N={0:'sec',4:'min',8:'hour',0xc:'day',0x20:'alm_s',0x24:'alm_m',0x28:'alm_h',0x2c:'alm_d',0x30:'int_en',0x34:'raw',0x3c:'mask',0x40:'?40',0x44:'?44',0x48:'?48',0x4c:'?4c',0x50:'spare',0x54:'spare_upd'}
print({n:hex(struct.unpack_from('<I',c.request(13,0x82001180+o))[0]) for o,n in N.items()})
print({hex(a):hex(struct.unpack_from('<I',c.request(13,a))[0]) for a in (0x82001408,0x8200140c,0x82001410,0x82001414,0x82001418,0x82001574)})
