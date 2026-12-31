#!/usr/bin/env python3
"""0.2.6 WLS regenerated + CLI r1 feature regression vs previous CLI r1. Artificial math signal only."""
import argparse,hashlib,json,math,shutil,struct,subprocess,tempfile,time,wave,re
from pathlib import Path
A=argparse.ArgumentParser();A.add_argument('binary',type=Path);A.add_argument('--baseline',type=Path,required=True);A.add_argument('--output',type=Path,required=True);a=A.parse_args();B=a.binary.resolve(); OLD=a.baseline.resolve()
def call(*cmd,code=0):
 t=time.monotonic();p=subprocess.run(list(map(str,cmd)),capture_output=True);dt=time.monotonic()-t
 assert p.returncode==code,(cmd,p.returncode,p.stderr.decode(errors='replace'))
 return p,round(dt,6)
def run(*args,code=0):return call(B,*args,code=code)
def old(*args,code=0):return call(OLD,*args,code=code)
def flac_parts(b):
 assert b[:4]==b'fLaC';at=4;records=[]
 while True:
  last=b[at]&128;typ=b[at]&127;n=int.from_bytes(b[at+1:at+4],'big');data=b[at+4:at+4+n];assert len(data)==n
  records.append((typ,data));at+=4+n
  if last:break
 return records,b[at:]
def without_vendor(data):
 n=int.from_bytes(data[:4],'little');return data[4+n:]
def check_flac_metadata_only(oldfile,newfile):
 a,af=flac_parts(oldfile.read_bytes());b,bf=flac_parts(newfile.read_bytes());assert af==bf;assert len(a)==len(b)
 for (ta,da),(tb,db) in zip(a,b):
  assert ta==tb
  if ta==4:assert without_vendor(da)==without_vendor(db)
  else:assert da==db
 assert flac_vendor(oldfile)==flac_vendor(newfile)=='TRIA-Codec-RS 0.2.6'
 assert oldfile.read_bytes()==newfile.read_bytes()
 return dict(encoded_frames_bytes=len(af),encoded_frames_sha256=sha(af),encoded_frames_equal=True,whole_file_equal=True,all_metadata_equal=True,old_vendor='TRIA-Codec-RS 0.2.6',new_vendor='TRIA-Codec-RS 0.2.6')
def sha(b):return hashlib.sha256(b).hexdigest()
def wav(path):
 fs=192000;n=fs;raw=bytearray()
 for i in range(n):
  t=i/fs
  for c in (0,1):
   x=.37*math.sin(2*math.pi*997*t+.2*c)+.13*math.sin(2*math.pi*7303*t+.43*c)+.08*math.sin(2*math.pi*48000*t+.13*c)
   if i==0:x=0
   k=max(-8388608,min(8388607,round(x*8388607)));raw+=k.to_bytes(3,'little',signed=True)
 with wave.open(str(path),'wb')as w:w.setnchannels(2);w.setsampwidth(3);w.setframerate(fs);w.writeframes(raw)
 return bytes(raw)
def read_wav(p,fs,ch,bits):
 with wave.open(str(p),'rb')as w:
  assert (w.getframerate(),w.getnchannels(),w.getsampwidth()*8)==(fs,ch,bits);return w.readframes(w.getnframes())
def probe(p):
 j=json.loads(subprocess.check_output(['ffprobe','-v','error','-show_streams','-show_format','-of','json',str(p)]))
 au=[x for x in j['streams']if x['codec_type']=='audio'];art=[x for x in j['streams']if x.get('disposition',{}).get('attached_pic')==1]
 assert len(au)==1
 return dict(codec=au[0].get('codec_name'),fs=int(au[0]['sample_rate']),channels=au[0]['channels'],bits_raw=au[0].get('bits_per_raw_sample'),bit_rate=au[0].get('bit_rate'),duration=j['format'].get('duration'),tags={k.lower():v for k,v in j['format'].get('tags',{}).items()},cover_codec=[x.get('codec_name')for x in art])
def ffpcm(p,bits=24):
 fmt='s24le'if bits==24 else 's16le';return subprocess.check_output(['ffmpeg','-v','error','-xerror','-i',str(p),'-map','0:a:0','-c:a','pcm_'+fmt,'-f',fmt,'pipe:1'])
def ffraw(raw,fs,bits):
 fmt='s24le'if bits==24 else 's16le'
 p=subprocess.run(['ffmpeg','-v','error','-xerror','-f',fmt,'-ar',str(fs),'-ac','2','-i','pipe:0','-f',fmt,'-c:a','pcm_'+fmt,'pipe:1'],input=raw,capture_output=True)
 assert p.returncode==0 and p.stdout==raw,(p.returncode,p.stderr)
def flac_vendor(path):
 b=path.read_bytes();at=4
 while at+4<=len(b):
  typ=b[at]&127;n=int.from_bytes(b[at+1:at+4],'big');data=b[at+4:at+4+n]
  if typ==4:
   ln=int.from_bytes(data[:4],'little');return data[4:4+ln].decode()
  if b[at]&128:break
  at+=4+n
 return None
p16=struct.Struct('<h')
def shift24to16(raw):
 o=bytearray()
 for i in range(0,len(raw),3):
  x=int.from_bytes(raw[i:i+3],'little',signed=True);y=max(-32768,min(32767,(x+128)>>8));o+=p16.pack(y)
 return bytes(o)
def widen16(raw):return b''.join((int.from_bytes(raw[i:i+2],'little',signed=True)<<8).to_bytes(3,'little',signed=True)for i in range(0,len(raw),2))
def stream(inp,*opts,rate,bits):
 p,dt=run('stream-pcm',inp,*opts)
 info=p.stderr.decode();m=re.search(r'(\d+) Hz, (\d+) ch, s(16|24)le, (\d+) frames',info)
 assert m and tuple(map(int,m.groups()[:3]))==(rate,2,bits),info
 frames=int(m[4]);assert len(p.stdout)==frames*2*(bits//8)
 # Actual FFmpeg pipe input receives exact sample bytes (raw stream, no WAV/container header).
 ffraw(p.stdout,rate,bits)
 p_old,_=old('stream-pcm',inp,*opts)
 is_flac=inp.read_bytes()[:4]==b'fLaC'
 exact=p_old.stdout==p.stdout
 if is_flac and '--via-mp3' not in opts:assert exact
 return p.stdout,dict(baseline_PCM_equal=exact,baseline_bytes=len(p_old.stdout),baseline_sha256=sha(p_old.stdout),rate=rate,channels=2,bits=bits,frames=frames,bytes=len(p.stdout),duration_s=round(frames/rate,9),wall_s=dt,sha256=sha(p.stdout),FFmpeg_raw_pipe_exact=True)
# Known 1x1 PNG from upstream synthetic metadata fixture; no album art copyrighted image.
png=bytes.fromhex('89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de0000000c4944415408d763f8cfc000000301010018dd8d550000000049454e44ae426082'.replace('1858','1858'))
# use exact verified upstream fixture CRC, bytes 0x18,0xDD,0x8D,0xB0
png=bytes.fromhex('89504e470d0a1a0a0000000d4948445200000001000000010802000000907753de0000000c4944415408d763f8cfc000000301010018dd8db00000000049454e44ae426082')
j={'binary_sha256':sha(B.read_bytes()),'baseline_sha256':sha(OLD.read_bytes()),'regression':{},'fixture':'192 kHz stereo24 1s analytic mixture of 997, 7303, 48000 Hz components; no music or recordings','CLI':{},'FLAC':{},'transcode':{},'stream':{}}
for args in (('--help',),('--version',)):
 p,dt=run(*args);q,_=old(*args);assert b'0.2.6' in p.stdout and b'CLI r1' in p.stdout and not p.stderr and b'CLI r1' in q.stdout and not q.stderr
 j['CLI'][args[0]]={'exit':p.returncode,'stdout_B':len(p.stdout),'stderr_B':len(p.stderr),'old_exit':q.returncode,'correct_version_and_r1':True}
for args in ((),('INVALID',),('--help','unexpected'),('--version','unexpected')):
 p,_=run(*args,code=1);assert not p.stdout and b'0.2.6' in p.stderr
 j['CLI'][' '.join(args) or '(no command)']={'exit':1,'stdout_B':0}
with tempfile.TemporaryDirectory(prefix='tria026_probe_')as d:
 d=Path(d);src=d/'synthetic.wav';raw=wav(src);cover=d/'cover.png';cover.write_bytes(png)
 tags=['--title','TRIA mathematics','--artist','test artist','--album','probe album','--track','1','--genre','test','--comment','synthetic only','--cover',cover]
 fl=d/'tagged.flac';p,et=run('encode-flac',src,fl,*tags);wr=d/'recovered.wav';p,dt=run('decode-flac',fl,wr)
 assert read_wav(wr,192000,2,24)==raw and ffpcm(fl)==raw
 flold=d/'tagged-original.flac';old('encode-flac',src,flold,*tags);assert ffpcm(flold)==raw
 j['regression']['tagged_FLAC']=check_flac_metadata_only(flold,fl)
 n0=d/'plain-original.flac';n1=d/'plain-r1.flac';old('encode-flac',src,n0);run('encode-flac',src,n1);assert n0.read_bytes()==n1.read_bytes()
 j['regression']['untagged_FLAC']={'whole_file_equal':True,'bytes':n0.stat().st_size,'sha256':sha(n0.read_bytes())}
 oldrec=d/'old_recovered.wav';old('decode-flac',fl,oldrec);assert oldrec.read_bytes()==wr.read_bytes();j['regression']['FLAC_old_and_new_decoder_WAV_exact']=True
 fmeta=probe(fl);assert fmeta['fs']==192000 and fmeta['channels']==2 and fmeta['bits_raw']=='24'
 flff=d/'from_ffmpeg.flac';call('ffmpeg','-y','-v','error','-i',src,'-c:a','flac',flff);ffback=d/'from_ffmpeg.wav';run('decode-flac',flff,ffback);assert read_wav(ffback,192000,2,24)==raw
 j['FLAC']=dict(WAV_B=src.stat().st_size,PCM_B=len(raw),FLAC_B=fl.stat().st_size,encode_wall_s=et,decode_wall_s=dt,PCM_sha256=sha(raw),self_exact=True,TRIA_to_FFmpeg_exact=True,FFmpeg_to_TRIA_exact=True,vendor=flac_vendor(fl),metadata=fmeta)
 def check_mp3(p,title):
  m=probe(p);assert (m['codec'],m['fs'],m['channels'])==('mp3',44100,2) and m['cover_codec']==['png']
  assert m['tags']['title']==title and m['tags']['artist']=='test artist' and m['tags']['album']=='probe album'
  ext=p.with_suffix('.extracted.png');run('read-tags',p,'--extract-cover',ext);assert ext.read_bytes()==png
  return dict(bytes=p.stat().st_size,cover_exact=True,metadata=m)
 direct=d/'direct.mp3';p,dt=run('flac-to-mp3',fl,direct,192)
 auto=d/'auto.mp3';run('encode-mp3',fl,auto,192);assert direct.read_bytes()==auto.read_bytes()
 j['transcode']['direct_file']={**check_mp3(direct,'TRIA mathematics'),'wall_s':dt,'auto_detect_encoding_bytes_equal':True}
 bpm=[]
 for bitrate in (128,192,320):
  a0=d/f'original-{bitrate}.mp3';a1=d/f'r1-{bitrate}.mp3'
  old('flac-to-mp3',flold,a0,bitrate);run('flac-to-mp3',fl,a1,bitrate)
  same_mp3=a0.read_bytes()==a1.read_bytes()
  x0=d/f'originaldec-{bitrate}.wav';x1=d/f'r1dec-{bitrate}.wav';old('decode-mp3',a0,x0);run('decode-mp3',a1,x1);same_wav=x0.read_bytes()==x1.read_bytes()
  # Independent FFmpeg decoding is a cross-implementation check, not lossless MP3.
  ff=ffpcm(a1,16);ffold=ffpcm(a0,16);assert ff and ffold
  bpm.append({'kbps':bitrate,'whole_MP3_equal':same_mp3,'old_bytes':a0.stat().st_size,'new_bytes':a1.stat().st_size,'old_sha256':sha(a0.read_bytes()),'new_sha256':sha(a1.read_bytes()),'old_and_new_WAV_equal':same_wav,'FFmpeg_decode_old_new_equal':ff==ffold,'both_FFmpeg_decoded':True,'new_FFmpeg_pcm_B':len(ff),'old_FFmpeg_pcm_B':len(ffold)})
 j['regression']['MP3']=bpm
 over=d/'override.mp3';run('flac-to-mp3',fl,over,192,'--title','override');j['transcode']['override']=check_mp3(over,'override');over0=d/'override-original.mp3';old('flac-to-mp3',flold,over0,192,'--title','override');j['regression']['override_MP3_equal']=over.read_bytes()==over0.read_bytes()
 indir=d/'source_batch';indir.mkdir();outdir=d/'batch_out'
 shutil.copy2(fl,indir/'a.flac');shutil.copy2(fl,indir/'B.FLAC');(indir/'ignore.txt').write_text('not audio')
 run('flac-to-mp3',indir,outdir,128);assert {x.name for x in outdir.iterdir()}=={'a.mp3','B.mp3'}
 outold=d/'batch_original';old('flac-to-mp3',indir,outold,128);j['regression']['batch_MP3_equal']=all((outold/f.name).read_bytes()==f.read_bytes()for f in outdir.glob('*.mp3'))
 j['transcode']['batch']=[dict(file=f.name,**check_mp3(f,'TRIA mathematics'))for f in sorted(outdir.glob('*.mp3'))]
 # direct raw output at native sampling rate equals source PCM24 byte-for-byte.
 direct_nat,m=stream(fl,'--s24le',rate=192000,bits=24);assert direct_nat==raw;j['stream']['native24']=m
 s24,m=stream(fl,'--rate',48000,'--s24le',rate=48000,bits=24);assert m['frames']==48000;j['stream']['direct48k24']=m
 outwav=d/'48k.wav';run('decode-flac',fl,outwav,'--rate',48000);assert read_wav(outwav,48000,2,24)==s24;j['stream']['direct48k24']['decode_flac_WAV_equal']=True
 s16,m=stream(fl,'--rate',48000,rate=48000,bits=16);assert s16==shift24to16(s24);j['stream']['direct48k16']=m;j['stream']['direct48k16']['24_to_16_round_clip_match']=True
 via,m=stream(fl,'--via-mp3',128,'--rate',48000,rate=48000,bits=16);j['stream']['via128_48k16']=m
 via24,m=stream(fl,'--via-mp3',128,'--rate',48000,'--s24le',rate=48000,bits=24);assert via24==widen16(via)
 j['stream']['via128_48k24']=m;j['stream']['via128_48k24']['widened16_exact']=True
 direct_preview,m=stream(outdir/'a.mp3','--rate',48000,rate=48000,bits=16);assert direct_preview==via;j['stream']['via128_48k16']['equals_direct_MP3_then_stream']=True
 for label,opts in [('rate0',['--rate','0']),('bad_bitrate',['--via-mp3','111']),('unknown',['--nonexistent'])]:
  p,_=run('stream-pcm',fl,*opts,code=1);assert not p.stdout;j['CLI'][label]={'exit':1,'stdout_B':0}
with a.output.open('x',encoding='utf-8')as f:json.dump(j,f,indent=2);f.write('\n')
print('All feature probes passed. PCM exact FLAC, metadata inheritance, override, batch, raw direct+preview, ffmpeg pipe; report:',a.output.name)
