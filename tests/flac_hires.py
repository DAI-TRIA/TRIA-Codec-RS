#!/usr/bin/env python3
"""FLAC sample-rate matrix on generated arithmetic PCM (not music or recording)."""
import argparse,hashlib,json,math,struct,subprocess,tempfile,time,wave
from pathlib import Path
def run(cmd,expected=0):
 t=time.monotonic();p=subprocess.run(list(map(str,cmd)),capture_output=True)
 assert p.returncode==expected,(p.returncode,p.stderr.decode(errors='replace'))
 return p,time.monotonic()-t
def read_pcm(wav,fs,ch,bits):
 with wave.open(str(wav),'rb')as w:
  assert (w.getframerate(),w.getnchannels(),w.getsampwidth()*8)==(fs,ch,bits)
  return w.readframes(w.getnframes())
def wav_file(path,fs,ch,bits,n,valid20=False):
 hi=(1<<(bits-1))-1;lo=-(1<<(bits-1));raw=bytearray()
 for i in range(n):
  t=i/fs
  for c in range(ch):
   # Non-musical test mixture, non-aligned final samples, zero and full-range sample.
   x=.38*math.sin(2*math.pi*(317+17*c)*t)+.09*math.cos(2*math.pi*(7103+100*c)*t)+.05*math.sin(2*math.pi*(113*t+6000*t*t))
   k=round(x*hi)
   if i%509==0:k=0
   if i==1:k=lo if c==0 else hi
   if valid20:k=(k//16)*16
   raw+=min(hi,max(lo,k)).to_bytes(bits//8,'little',signed=True)
 with wave.open(str(path),'wb')as w:
  w.setnchannels(ch);w.setsampwidth(bits//8);w.setframerate(fs);w.writeframes(raw)
 return bytes(raw)
def probe(p):
 j=json.loads(subprocess.check_output(['ffprobe','-v','error','-show_entries','stream=sample_rate,channels,bits_per_raw_sample','-of','json',str(p)]))['streams'][0]
 return int(j['sample_rate']),int(j['channels']),int(j['bits_per_raw_sample'])
def ff_pcm(p,bits):
 fmt='s16le' if bits==16 else 's24le'
 return subprocess.check_output(['ffmpeg','-v','error','-xerror','-i',str(p),'-map','0:a:0','-f',fmt,'-c:a','pcm_'+fmt,'pipe:1'])
def main():
 p=argparse.ArgumentParser();p.add_argument('bin');p.add_argument('--output',type=Path,required=True);args=p.parse_args()
 b=Path(args.bin).resolve();ret={'rates':[],'negative':[]}
 with tempfile.TemporaryDirectory(prefix='tria_hires_matrix_')as d:
  d=Path(d)
  for fs in [44100,48000,88200,96000,176400,192000]:
   for ch in [1,2]:
    for bits in [16,24]:
     n=fs if (fs,ch,bits)==(192000,2,24) else 4097
     tag=f'{fs}-{ch}-{bits}';w=d/(tag+'.wav');pcm=wav_file(w,fs,ch,bits,n)
     fl=d/(tag+'.flac');w_r=d/(tag+'-r1.wav');fl_ff=d/(tag+'-ff.flac');w_ff=d/(tag+'-ff-r1.wav')
     _,et=run([b,'encode-flac',w,fl]);_,dt=run([b,'decode-flac',fl,w_r]);assert probe(fl)==(fs,ch,bits)
     assert read_pcm(w_r,fs,ch,bits)==pcm and ff_pcm(fl,bits)==pcm
     run(['ffmpeg','-y','-v','error','-i',w,'-c:a','flac',fl_ff]);assert probe(fl_ff)==(fs,ch,bits)
     run([b,'decode-flac',fl_ff,w_ff]);assert read_pcm(w_ff,fs,ch,bits)==pcm
     ret['rates'].append(dict(fs=fs,ch=ch,bits=bits,frames=n,PCM_B=len(pcm),WAV_B=w.stat().st_size,TRIA_FLAC_B=fl.stat().st_size,FFmpeg_FLAC_B=fl_ff.stat().st_size,encode_wall_s=round(et,6),decode_wall_s=round(dt,6),self_PCM_exact=True,TRIA_to_FFmpeg_PCM_exact=True,FFmpeg_to_TRIA_PCM_exact=True,ffprobe_exact=True,PCM_sha256=hashlib.sha256(pcm).hexdigest()))
  w=d/'valid20_in_24.wav';pcm=wav_file(w,192000,2,24,4097,True)
  # Standard PCM24 with low four bits zero, no claim of native 20-bit format.
  fl=d/'valid20_in_24.flac';wr=d/'valid20_in_24_rt.wav';run([b,'encode-flac',w,fl]);run([b,'decode-flac',fl,wr])
  assert probe(fl)==(192000,2,24) and read_pcm(wr,192000,2,24)==pcm and ff_pcm(fl,24)==pcm
  ret['valid20_in_24']={'PCM_exact':True,'storage_bit_depth':24,'effective_bits':20,'input_WAV_tag':1}
  # Explicitly declared 20-bit tag1, and WAVE_FORMAT_EXTENSIBLE 24 storage/20 valid bits.
  fs=192000;ch=2;ba=6;pcm=pcm[:ba*32]
  def riff(fmt):
   body=b'WAVEfmt '+struct.pack('<I',len(fmt))+fmt+b'data'+struct.pack('<I',len(pcm))+pcm
   return b'RIFF'+struct.pack('<I',len(body))+body
  classic=struct.pack('<HHIIHH',1,ch,fs,fs*ba,ba,20)
  ext=struct.pack('<HHIIHHHHI',65534,ch,fs,fs*ba,ba,24,22,20,3)+bytes.fromhex('0100000000001000800000aa00389b71')
  for k,fmt in [('plain_PCM20',classic),('extensible_valid20_storage24',ext)]:
   p=d/(k+'.wav');p.write_bytes(riff(fmt));target=d/(k+'.flac')
   res,_=run([b,'encode-flac',p,target],1);assert not target.exists()
   ret['negative'].append(dict(case=k,exit=1,error=res.stderr.decode().strip(),no_output=True))
 with args.output.open('x')as f:json.dump(ret,f,indent=2);f.write('\n')
 print('PASS',len(ret['rates']),'rate/bit/channel conditions × 3 PCM comparisons; PCM24 with 20 effective bits exact; 2 native input declarations rejected.')
if __name__=='__main__':main()
