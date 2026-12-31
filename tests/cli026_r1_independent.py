#!/usr/bin/env python3
"""Independent 0.2.6 old vs CLI r1 regression; artificial diagnostic only."""
import sys,subprocess,wave,struct,zlib,hashlib,tempfile,json
from pathlib import Path
import numpy as np
old,new,out=map(Path,sys.argv[1:4]);old=old.resolve();new=new.resolve()
def call(*a,expected=0,cwd=None):
 q=subprocess.run(list(map(str,a)),cwd=cwd,stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=120)
 assert expected is None or q.returncode==expected,(str(a[0]),list(map(str,a[1:3])),q.returncode,q.stderr.decode(errors='replace')[:500]);return q
def sha(b):return hashlib.sha256(b).hexdigest()
def i24(a):
 x=np.asarray(a,'i8').reshape(-1)&0xffffff
 return np.stack([x&255,(x>>8)&255,(x>>16)&255],axis=1).astype('u1').tobytes()
def png():
 def sec(k,d):return struct.pack('>I',len(d))+k+d+struct.pack('>I',zlib.crc32(k+d)&0xffffffff)
 return b'\x89PNG\r\n\x1a\n'+sec(b'IHDR',struct.pack('>IIBBBBB',1,1,8,2,0,0,0))+sec(b'IDAT',zlib.compress(b'\0\xaa\x12\x48'))+sec(b'IEND',b'')
def flac_parts(b):
 assert b[:4]==b'fLaC';p=4;vendor=None;records=[]
 while True:
  h=b[p];ln=int.from_bytes(b[p+1:p+4],'big');payload=b[p+4:p+4+ln];p+=4+ln
  if h&127==4:
   n=int.from_bytes(payload[:4],'little');vendor=payload[4:4+n].decode()
   records.append((h,payload[4+n:]))
  else:records.append((h,payload))
  if h&128:break
 return vendor,records,b[p:]
def wavread(p):
 with wave.open(str(p),'rb') as w:return (w.getframerate(),w.getnchannels(),w.getsampwidth(),w.readframes(w.getnframes()))
def info(b):
 d={'sha256':sha(b.read_bytes()),'bytes':b.stat().st_size}
 for option in ('--help','--version','invalid-test-operation'):
  q=call(b,option,expected=None)
  d[option]={'status':q.returncode,'stdout_first':q.stdout.decode(errors='replace').splitlines()[:1],'stderr_first':q.stderr.decode(errors='replace').splitlines()[:1]}
 return d
res={'old':info(old),'r1':info(new),'tests':[]};assert res['r1']['--help']['status']==0 and res['r1']['--version']['status']==0 and res['r1']['invalid-test-operation']['status']!=0
assert any('0.2.6' in s for s in res['r1']['--version']['stdout_first'])
with tempfile.TemporaryDirectory(prefix='tria026_r1_audit_') as ts:
 d=Path(ts);fs=192000;n=192000;t=np.arange(n)/fs
 a=np.rint(np.column_stack((.4*np.sin(2*np.pi*1000*t)+.4*np.sin(2*np.pi*48000*t),.4*np.sin(2*np.pi*1000*t)-.4*np.sin(2*np.pi*48000*t)))*8388607).astype('i4')
 raw=i24(a);w=d/'master.wav';p=d/'cover.png';p.write_bytes(png())
 with wave.open(str(w),'wb') as a:a.setparams((2,3,fs,n,'NONE',''));a.writeframes(raw)
 fl=[]
 for i,b in enumerate((old,new)):
  f=d/f'master{i}.flac';call(b,'encode-flac',w,f,'--title','Diagnostic fixture','--artist','DAI0654-TRIA','--album','Codec verification','--cover',p)
  dec=call('ffmpeg','-nostdin','-v','error','-xerror','-i',f,'-map','0:a:0','-f','s24le','-c:a','pcm_s24le','pipe:1').stdout;assert dec==raw
  fl.append(f)
 v0,r0,x0=flac_parts(fl[0].read_bytes());v1,r1,x1=flac_parts(fl[1].read_bytes())
 assert (v0,v1)==('TRIA-Codec-RS 0.1.7','TRIA-Codec-RS 0.2.6') and r0==r1 and x0==x1
 res['tests'].append({'operation':'tagged FLAC','source_PCM_sha':sha(raw),'old_vendor':v0,'new_vendor':v1,'metadata_except_vendor_and_frames_equal':True,'FFmpeg_exact_both':True,'bytes':fl[0].stat().st_size})
 # Old/new direct MP3 output incl metadata, picture.
 for br in (128,320):
  ms=[]
  for i,b in enumerate((old,new)):
   m=d/f'{br}_{i}.mp3';call(b,'flac-to-mp3',fl[i],m,br);ms.append(m)
  assert ms[0].read_bytes()==ms[1].read_bytes()
  res['tests'].append({'operation':'flac-to-mp3','kbps':br,'bytes':ms[0].stat().st_size,'MP3_SHA':sha(ms[0].read_bytes()),'all_bytes_equal':True})
 # All six native/direct rate-format combinations and two preview paths.
 for rate in (192000,44100,48000):
  for bits in (16,24):
   opt=['--rate',rate]+(['--s24le'] if bits==24 else [])
   before={p.name for p in d.iterdir()}
   y=[call(b,'stream-pcm',f,*opt,cwd=d).stdout for b,f in zip((old,new),fl)]
   assert y[0]==y[1] and before=={p.name for p in d.iterdir()}
   if rate==192000 and bits==24:assert y[0]==raw
   res['tests'].append({'operation':'direct stream','fs':rate,'bits':bits,'bytes':len(y[0]),'PCM_SHA':sha(y[0]),'equal':True,'original_PCM_exact':rate==192000 and bits==24})
 for bits in (16,24):
  opt=['--via-mp3','128','--rate','48000']+(['--s24le'] if bits==24 else [])
  y=[call(b,'stream-pcm',f,*opt).stdout for b,f in zip((old,new),fl)]
  assert y[0]==y[1]
  res['tests'].append({'operation':'via 128 preview','fs':48000,'bits':bits,'bytes':len(y[0]),'frames':len(y[0])//(2*(bits//8)),'equal':True,'MP3_lossy':True})
 ws=[]
 for i,b in enumerate((old,new)):
  p=d/f'dec{i}.wav';call(b,'decode-flac',fl[i],p,'--rate','48000');ws.append(p.read_bytes())
 assert ws[0]==ws[1]
 res['tests'].append({'operation':'decode-flac --rate 48000','WAV_bytes':len(ws[0]),'WAV_equal':True})
 for b,f in zip((old,new),fl):
  q=call(b,'stream-pcm',f,'--rate',0,expected=1);assert len(q.stdout)==0
 res['tests'].append({'operation':'invalid rate zero','both_rejected_stdout_empty':True})
res['scope']='Finite synthetic signal regression. No DAC hardware, gapless, fixed-memory or broad codec conformance certification. MP3 and resampling are lossy.'
out.write_text(json.dumps(res,indent=2)+'\n')
print(json.dumps(res,indent=2))
