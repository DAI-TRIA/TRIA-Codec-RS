#!/usr/bin/env python3
"""Independent v0.2.6 synthetic diagnostic only; no protected recordings."""
import sys,subprocess,math,struct,hashlib,json,tempfile,wave,zlib,time,os
from pathlib import Path
import numpy as np
B=Path(sys.argv[1]).resolve();out=Path(sys.argv[2])
def run(*args,input=None,expected=0,cwd=None):
 t=time.perf_counter();q=subprocess.run(list(map(str,args)),input=input,stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=120,cwd=cwd)
 dt=time.perf_counter()-t
 if expected is not None and q.returncode!=expected:raise AssertionError((list(map(str,args[:4])),q.returncode,q.stderr.decode(errors='replace')[:512]))
 return q,dt
def call(*args,**kwargs):return run(*args,**kwargs)[0]
def sha(b):return hashlib.sha256(b).hexdigest()
def i24(a):
 y=np.asarray(a,dtype=np.int64).reshape(-1)&0xffffff
 return np.stack((y&255,(y>>8)&255,(y>>16)&255),axis=1).astype('u1').tobytes()
def from24(b,ch=2):
 a=np.frombuffer(b,'u1').astype('i4').reshape(-1,3)
 z=a[:,0]|(a[:,1]<<8)|(a[:,2]<<16);z=(z^0x800000)-0x800000
 return z.reshape(-1,ch)
def from16(b,ch=2):return np.frombuffer(b,'<i2').reshape(-1,ch).astype('i4')
def source(p,fs,a):
 b=i24(a);n=len(a)
 with wave.open(str(p),'wb') as w:w.setparams((a.shape[1],3,fs,n,'NONE',''));w.writeframes(b)
 return b
def crc(b,bits,poly):
 x=0;mask=(1<<bits)-1;hi=1<<(bits-1)
 for v in b:
  x^=v<<(bits-8)
  for _ in range(8):x=((x<<1)^poly if x&hi else x<<1)&mask
 return x
def native20(a,fs=192000):
 n=len(a);assert (n,a.shape[1])==(16,2)
 h=bytes([0xff,0xf8,0x63,0x1a,0,n-1]);h+=bytes([crc(h,8,7)]);f=h
 for c in range(2):
  bits=''.join(f'{int(x)&0xfffff:020b}' for x in a[:,c]);f+=b'\x02'+int(bits,2).to_bytes(len(bits)//8,'big')
 f+=crc(f,16,0x8005).to_bytes(2,'big')
 si=struct.pack('>HH',n,n)+len(f).to_bytes(3,'big')*2+((fs<<44)|(1<<41)|(19<<36)|n).to_bytes(8,'big')+hashlib.md5(i24(a)).digest()
 return b'fLaC'+bytes([0x80,0,0,34])+si+f
def png():
 def sec(k,d):return struct.pack('>I',len(d))+k+d+struct.pack('>I',zlib.crc32(k+d)&0xffffffff)
 return b'\x89PNG\r\n\x1a\n'+sec(b'IHDR',struct.pack('>IIBBBBB',1,1,8,2,0,0,0))+sec(b'IDAT',zlib.compress(b'\x00\x15\x87\xe2'))+sec(b'IEND',b'')
def wavread(p):
 with wave.open(str(p),'rb') as w:return w.getframerate(),w.getnchannels(),w.getsampwidth(),w.readframes(w.getnframes())
def ffprobe(p):
 return json.loads(call('ffprobe','-v','error','-show_streams','-show_format','-of','json',p).stdout)
def ffdecode(p,bits):
 fmt='s'+str(bits)+'le'
 return call('ffmpeg','-nostdin','-v','error','-xerror','-i',p,'-map','0:a:0','-f',fmt,'-c:a','pcm_'+fmt,'pipe:1').stdout
def snr(a,b):
 a=np.asarray(a,dtype='f8');b=np.asarray(b,dtype='f8')
 return float(10*np.log10(np.sum(a*a)/max(1e-20,np.sum((a-b)**2))))
def vendor(raw):
 assert raw[:4]==b'fLaC';p=4
 while p+4<=len(raw):
  h=raw[p];n=int.from_bytes(raw[p+1:p+4],'big');b=raw[p+4:p+4+n];p+=4+n
  if h&127==4: return b[4:4+int.from_bytes(b[:4],'little')].decode()
  if h&128:break
 return None
def stream(d,f,*args,expected=0):
 before={p.name for p in d.iterdir()}
 q,dt=run(B,'stream-pcm',f,*args,cwd=d,expected=expected)
 after={p.name for p in d.iterdir()};assert before==after,(before,after)
 return q,dt
result={'binary_sha256':sha(B.read_bytes()),'binary_B':B.stat().st_size,'source_fixture':'arithmetic 1k+48k synthetic diagnostics, not music or recordings','head':{},'tests':[]}
for option in ('--help','--version'):
 q=call(B,option,expected=None)
 result['head'][option]={'status':q.returncode,'stdout_B':len(q.stdout),'stderr_first':q.stderr.decode().splitlines()[0]}
with tempfile.TemporaryDirectory(prefix='tria026_indep_') as ts:
 d=Path(ts);fs=192000;n=fs;t=np.arange(n)/fs
 # Exact self-test formula; independently calculated reference and CLI routes.
 p=d/'master.wav';f=d/'master.flac';c=d/'cover.png';c.write_bytes(png())
 s=np.column_stack((.4*np.sin(2*np.pi*1000*t)+.4*np.sin(2*np.pi*48000*t),.4*np.sin(2*np.pi*1000*t)-.4*np.sin(2*np.pi*48000*t)))
 a=np.rint(s*8388607).astype('i4');raw=source(p,fs,a)
 q,dt=run(B,'encode-flac',p,f,'--title','Diagnostic fixture','--artist','DAI0654-TRIA','--album','Codec verification','--cover',c)
 assert ffdecode(f,24)==raw
 result['tests'].append({'test':'tagged original FLAC','PCM_B':len(raw),'PCM_sha':sha(raw),'FLAC_B':f.stat().st_size,'vendor':vendor(f.read_bytes()),'ffdecode_exact':True,'wall_s':dt})
 q,dt=stream(d,f,'--s24le');assert q.stdout==raw
 result['tests'].append({'test':'native-rate FLAC to stdout s24le','bytes':len(q.stdout),'PCM_exact':True,'wall_s':dt,'stderr':q.stderr.decode().strip()})
 q48,dt48=stream(d,f,'--rate',48000,'--s24le');y48=from24(q48.stdout);assert y48.shape==(48000,2)
 q16,dt16=stream(d,f,'--rate',48000);assert len(q16.stdout)==48000*4
 assert np.array_equal(from16(q16.stdout),np.clip((y48+128)>>8,-32768,32767))
 w=d/'dac48.wav';run(B,'decode-flac',f,w,'--rate',48000);assert wavread(w)==(48000,2,3,q48.stdout)
 # Independent FFmpeg pipe receiver, no files.
 pipe=call('ffmpeg','-nostdin','-v','error','-xerror','-f','s24le','-ar','48000','-ac','2','-i','pipe:0','-f','s24le','-c:a','pcm_s24le','pipe:1',input=q48.stdout);assert pipe.stdout==q48.stdout
 ref48=np.rint(.4*np.sin(2*np.pi*1000*np.arange(48000)/48000)*8388607)
 result['tests'].append({'test':'192k FLAC to 48k','s24le_B':len(q48.stdout),'s16le_B':len(q16.stdout),'frames':len(y48),'s24_matches_decode_flac_wave':True,'s16_round_from_24_exact':True,'FFmpeg_pipe_receiver_exact':True,'waveform_SNR_left_middle_dB':snr(ref48[2000:46000],y48[2000:46000,0]),'wall_s24_s':dt48,'wall_s16_s':dt16,'stderr':q48.stderr.decode().strip()})
 q44,dt44=stream(d,f,'--rate',44100,'--s24le');y44=from24(q44.stdout);assert y44.shape==(44100,2)
 ref44=np.rint(.4*np.sin(2*np.pi*1000*np.arange(44100)/44100)*8388607)
 result['tests'].append({'test':'exact self-test signal independently via CLI','target_fs':44100,'frames':len(y44),'SNR_left_ref_1k_2000_42000_dB':snr(ref44[2000:42000],y44[2000:42000,0]),'wall_s':dt44})
 # Direct FLAC->MP3 with inherited tags and artwork, automatically 44.1k.
 m=d/'direct.mp3';before={x.name for x in d.iterdir()};q,dt=run(B,'flac-to-mp3',f,m,128,cwd=d)
 assert {x.name for x in d.iterdir()}==before|{m.name}
 jj=ffprobe(m);audio=next(x for x in jj['streams'] if x['codec_type']=='audio');pic=next(x for x in jj['streams'] if x['codec_type']=='video')
 assert (audio['codec_name'],audio['sample_rate'],audio['channels'],audio['bit_rate'])==('mp3','44100',2,'128000')
 assert pic['disposition']['attached_pic']==1
 tags=jj['format']['tags'];assert tags['title']=='Diagnostic fixture' and tags['artist']=='DAI0654-TRIA'
 cp=d/'readcover.png';run(B,'read-tags',m,'--extract-cover',cp);assert cp.read_bytes()==c.read_bytes()
 m2=d/'direct-alt.mp3';run(B,'encode-mp3',f,m2,128);assert m2.read_bytes()==m.read_bytes()
 result['tests'].append({'test':'FLAC to MP3 direct; alternative command exact, no temp file','MP3_B':m.stat().st_size,'mp3_sha':sha(m.read_bytes()),'FFprobe_FS':audio['sample_rate'],'FFprobe_CBR':audio['bit_rate'],'tags_inherited':True,'attached_pic_and_bytes_exact':True,'wall_s':dt})
 # Preview must equal separately transcode followed by the same CLI decode/resample.
 prev,dtp=stream(d,f,'--via-mp3',128,'--rate',48000)
 p24out,dtp24=stream(d,f,'--via-mp3',128,'--rate',48000,'--s24le')
 manual,dtm=stream(d,m,'--rate',48000)
 assert prev.stdout==manual.stdout
 pv16=from16(prev.stdout);pv24=from24(p24out.stdout)
 assert np.array_equal(pv16<<8,pv24)
 ffprev=call('ffmpeg','-nostdin','-v','error','-xerror','-f','s16le','-ar','48000','-ac','2','-i','pipe:0','-f','s16le','-c:a','pcm_s16le','pipe:1',input=prev.stdout)
 assert ffprev.stdout==prev.stdout
 result['tests'].append({'test':'in-memory MP3 preview','frames_48k':len(pv16),'duration_s':len(pv16)/48000,'s16le_B':len(prev.stdout),'s24le_B':len(p24out.stdout),'manual_MP3_then_stream_exact':True,'s24le_is_shifted_16':True,'FFmpeg_pipe_receiver_exact':True,'wall_s':dtp,'stderr':prev.stderr.decode().strip()})
 # Sampled transfer function on a few independent tones, not a whole stopband guarantee.
 tone_rows=[]
 for f0,f1 in ((1000,21800),(23000,24100),(25500,38100),(48017,72000)):
  ns=fs//4;ts2=np.arange(ns)/fs
  tones=np.rint(np.column_stack((.5*np.sin(2*np.pi*f0*ts2+.3),.5*np.sin(2*np.pi*f1*ts2+.7)))*8388607)
  tone_p=d/'tone.wav';source(tone_p,fs,tones)
  v,dt=stream(d,tone_p,'--rate',48000,'--s24le');y=from24(v.stdout).astype('f8')[1000:-1000]/8388608
  for idx,freq in enumerate((f0,f1)):
   amp=float((np.mean(y[:,idx]**2)**.5)/(.5/math.sqrt(2)))
   tone_rows.append({'input_Hz':freq,'output_fs':48000,'rms_gain_dB':20*math.log10(max(amp,1e-18))})
 result['tests'].append({'test':'separate sampled tone response (central RMS, no clipping)','tone_results':tone_rows,'not_full_band_proof':True})
 q,_=stream(d,f,'--rate',0,expected=1);assert not q.stdout
 # Native20 valid FLAC + known ff decoder acceptance, TRIA must reject.
 x=(np.arange(32).reshape(16,2)-16)*257;f20=d/'native20.flac';f20.write_bytes(native20(x));assert ffdecode(f20,24)==i24(x<<4)
 assert next(x for x in ffprobe(f20)['streams'] if x['codec_type']=='audio')['bits_per_raw_sample']=='20'
 w20=d/'must_not_create.wav';q=call(B,'decode-flac',f20,w20,expected=1);assert not w20.exists()
 result['tests'].append({'test':'true native20 FLAC rejected','FFmpeg_pcm_exact':True,'ffprobe_bits':20,'TRIA_exit':q.returncode,'stderr':q.stderr.decode().strip(),'output_created':False})
out.write_text(json.dumps(result,ensure_ascii=False,indent=2)+'\n');print(json.dumps(result,ensure_ascii=False,indent=2))
