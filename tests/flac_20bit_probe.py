#!/usr/bin/env python3
"""High-rate and actual 20-bit container counterexamples. Artificial signals only."""
import sys,subprocess,struct,math,hashlib,json,tempfile,wave
from pathlib import Path
B=Path(sys.argv[1]).resolve();out=Path(sys.argv[2])
def call(*args):
 return subprocess.run(list(map(str,args)),stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=90)
def req(*args):
 q=call(*args);assert q.returncode==0,(args,q.stderr.decode(errors='replace'));return q.stdout
def p24(seq):return b''.join(int(x).to_bytes(3,'little',signed=True) for x in seq)
def pcm(fs,n,bits):
 peak=(1<<(bits-1))-1
 x=[int(round(peak*(.42*math.sin(2*math.pi*(51*i/fs+90*(i/fs)**2)+c*.3)+.14*math.sin(2*math.pi*33227*i/fs+c*.2)))) for i in range(n) for c in range(2)]
 x[:4]=[-peak-1,peak,0,0];x[-2:]=[0,0];return x
def write24(p,fs,x):
 with wave.open(str(p),'wb') as w:
  w.setparams((2,3,fs,len(x)//2,'NONE',''));w.writeframes(p24(x))
def ffpcm(p):return req('ffmpeg','-nostdin','-v','error','-xerror','-i',p,'-c:a','pcm_s24le','-f','s24le','pipe:1')
def sha(b):return hashlib.sha256(b).hexdigest()
def crc(b,bits,poly):
 c=0;mask=(1<<bits)-1;hi=1<<(bits-1)
 for v in b:
  c^=v<<(bits-8)
  for i in range(8):c=((c<<1)^poly if c&hi else c<<1)&mask
 return c
def native20(x,fs=192000):
 # 16 stereo frames, verbatim, fixed-block frame number 0, 20-bit samples.
 n=len(x)//2; assert n==16
 # sync+reserved+fixed strategy; block code6, SR code3, 2ch indep, sample size code5
 header=bytes([0xff,0xf8,0x63,0x1a,0,n-1]);header+=bytes([crc(header,8,0x07)])
 f=header
 for c in range(2):
  bits=''.join(f'{x[i*2+c]&((1<<20)-1):020b}' for i in range(n)); payload=int(bits,2).to_bytes(len(bits)//8,'big')
  f+=b'\x02'+payload
 f+=crc(f,16,0x8005).to_bytes(2,'big')
 si=struct.pack('>HH',n,n)+len(f).to_bytes(3,'big')*2+((fs<<44)|(1<<41)|(19<<36)|n).to_bytes(8,'big')+hashlib.md5(p24(x)).digest()
 assert len(si)==34
 return b'fLaC'+bytes([0x80,0,0,34])+si+f
def chunks(fmt,data):
 body=b'WAVE'+b'fmt '+struct.pack('<I',len(fmt))+fmt+b'data'+struct.pack('<I',len(data))+data
 return b'RIFF'+struct.pack('<I',len(body))+body
rows=[]
with tempfile.TemporaryDirectory(prefix='tria_hires_') as td:
 d=Path(td);fs=192000;n=16403
 for valid20 in (False,True):
  x=pcm(fs,n,20 if valid20 else 24)
  if valid20:x=[v<<4 for v in x]
  p=d/'plain24.wav';f=d/'out.flac';b=d/'back.wav'
  write24(p,fs,x);raw=p24(x)
  req(B,'encode-flac',p,f);req(B,'decode-flac',f,b)
  with wave.open(str(b),'rb') as w: assert w.getparams()[:4]==(2,3,fs,n) and w.readframes(n)==raw
  assert ffpcm(f)==raw
  # Native FFmpeg24 bit FLAC -> TRIA CLI
  g=d/'ff.flac';req('ffmpeg','-nostdin','-y','-v','error','-i',p,'-c:a','flac',g);req(B,'decode-flac',g,b)
  with wave.open(str(b),'rb') as w: assert w.getparams()[:4]==(2,3,fs,n) and w.readframes(n)==raw
  rows.append({'case':'native PCM24' if not valid20 else '20 significant bits stored as PCM24','fs':fs,'frames':n,'PCM_SHA':sha(raw),'PCM_B':len(raw),'FLAC_B':f.stat().st_size,'exact_self_and_cross_both_directions':True})
 # Valid WAVE_FORMAT_EXTENSIBLE PCM24 storage with valid bits20.
 x=pcm(fs,16,20);data=p24([v<<4 for v in x]);fmt=struct.pack('<HHIIHHHHI',0xfffe,2,fs,fs*6,6,24,22,20,3)+bytes.fromhex('0100000000001000800000aa00389b71')
 p=d/'valid20.wav';p.write_bytes(chunks(fmt,data));assert ffpcm(p)==data
 f=d/'must_reject.flac';q=call(B,'encode-flac',p,f)
 assert q.returncode!=0 and not f.exists()
 rows.append({'case':'WAVE_FORMAT_EXTENSIBLE 20 valid/24 storage','FFmpeg_decode_exact':True,'TRIA_encode_status':q.returncode,'stderr':q.stderr.decode().strip(),'created_output':f.exists()})
 # Real native 20-bit FLAC bitstream (not merely patched STREAMINFO).
 f=d/'native20.flac';f.write_bytes(native20(x));assert ffpcm(f)==data
 meta=json.loads(req('ffprobe','-v','error','-select_streams','a:0','-show_streams','-of','json',f))
 s=meta['streams'][0]; assert s.get('bits_per_raw_sample')=='20' and s.get('sample_rate')==str(fs)
 b=d/'must_reject.wav';q=call(B,'decode-flac',f,b)
 assert q.returncode!=0 and not b.exists()
 rows.append({'case':'native 20-bit FLAC','FFmpeg_decode_exact':True,'ffprobe_raw_bits':s['bits_per_raw_sample'],'TRIA_decode_status':q.returncode,'stderr':q.stderr.decode().strip(),'created_output':b.exists(),'FLAC_sha':sha(f.read_bytes())})
result={'binary_sha':sha(B.read_bytes()),'rows':rows}
with out.open('x', encoding='utf-8') as f: json.dump(result,f,ensure_ascii=False,indent=2);f.write('\n')
print(json.dumps(result,ensure_ascii=False,indent=2))
