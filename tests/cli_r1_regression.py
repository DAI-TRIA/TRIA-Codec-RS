#!/usr/bin/env python3
"""R1 regression using arithmetic, non-musical PCM only, no external recordings.

Run with an original 0.2.4 CLI and patched r1 CLI:
  python3 tests/cli_r1_regression.py old_cli new_cli --output regression.json
Requires Python 3 stdlib and FFmpeg; writes only temporary fixture files and a new JSON report.
"""
import argparse, hashlib, json, math, struct, subprocess, tempfile, wave
from pathlib import Path

def sha(b): return hashlib.sha256(b).hexdigest()
def cmd(bin_, *args):
    return subprocess.run([str(bin_), *(str(a) for a in args)], capture_output=True)
def checked(bin_, *args):
    p=cmd(bin_,*args)
    if p.returncode:
        raise RuntimeError(p.stderr.decode(errors='replace'))
    return p.stdout
def pcm_fixture(path,fs,ch,bits):
    # Short exact PCM, one-frame tail, zero, extreme, finite chirp and a deterministic pulse.
    n=4097
    buf=bytearray()
    hi=(1<<(bits-1))-1
    lo=-(1<<(bits-1))
    for i in range(n):
        t=i/fs
        for c in range(ch):
            x=0.32*math.sin(2*math.pi*((431+37*c)*t+200*t*t))+0.12*math.cos(2*math.pi*(1731+300*c)*t)
            if i%341==0:x+=0.3
            k=int(round(x*hi))
            if i in (0,1,n-1):k=(lo if c==0 else hi) if i==1 else 0
            buf+=max(lo,min(hi,k)).to_bytes(bits//8,'little',signed=True)
    with wave.open(str(path),'wb') as w:
        w.setnchannels(ch);w.setsampwidth(bits//8);w.setframerate(fs);w.writeframes(buf)
    return bytes(buf)
def raw_pcm(path,fs,ch,bits):
    with wave.open(str(path),'rb') as w:
        assert (w.getframerate(),w.getnchannels(),w.getsampwidth()*8)==(fs,ch,bits)
        return w.readframes(w.getnframes())
def ff_pcm(path,bits):
    fmt='s16le' if bits==16 else 's24le'
    return subprocess.check_output(['ffmpeg','-v','error','-xerror','-i',str(path),'-map','0:a:0','-c:a','pcm_'+fmt,'-f',fmt,'pipe:1'])
def extract_flac(b):
    assert b[:4]==b'fLaC';at=4;blocks=[]
    while True:
        h=b[at];typ=h&127;n=int.from_bytes(b[at+1:at+4],'big');at+=4
        blocks.append((typ,b[at:at+n]));at+=n
        if h&128:break
    return blocks,b[at:]
def vendor_of(blocks):
    vb=[data for typ,data in blocks if typ==4];assert len(vb)==1
    data=vb[0];n=struct.unpack('<I',data[:4])[0]
    return data[4:4+n],data[4+n:]
def main():
    a=argparse.ArgumentParser();a.add_argument('old');a.add_argument('new');a.add_argument('--output',type=Path,required=True);a=a.parse_args()
    old,new=(Path(a.old).resolve(),Path(a.new).resolve())
    report={'old_executable_sha256':sha(old.read_bytes()),'new_executable_sha256':sha(new.read_bytes()),'fixture':'arithmetic PCM; no recordings','CLI':{},'FLAC':[],'MP3':[]}
    for name,args in [('help',('--help',)),('version',('--version',)),('noargs',()),('unknown',('--r1-regression-missing',))]:
        p,q=cmd(old,*args),cmd(new,*args)
        report['CLI'][name]={'old_exit':p.returncode,'new_exit':q.returncode,'new_stdout_B':len(q.stdout),'new_stderr_B':len(q.stderr)}
        if name=='help': assert p.returncode==1 and q.returncode==0 and b'0.2.4 (CLI r1)' in q.stdout and b'--version' in q.stdout and not q.stderr
        elif name=='version': assert p.returncode==1 and q.returncode==0 and q.stdout.strip()==b'tria_codec 0.2.4 (CLI r1)' and not q.stderr
        else: assert p.returncode==q.returncode==1
    with tempfile.TemporaryDirectory(prefix='tria_cli_r1_test_')as t:
        r=Path(t)
        for fs in (32000,44100,48000):
            for ch in (1,2):
                for bits in (16,24):
                    stem=f'flac{fs}-{ch}-{bits}';src=r/(stem+'.wav')
                    pcm=pcm_fixture(src,fs,ch,bits)
                    for tagged in (False,True):
                        pair=[r/f'{stem}-{tagged}-{i}.flac' for i in (0,1)]
                        flags=['--title','TRIA CLI regression','--artist','test'] if tagged else []
                        for b,p in zip((old,new),pair):checked(b,'encode-flac',src,p,*flags)
                        x,y=(p.read_bytes()for p in pair)
                        bx,fx=extract_flac(x);by,fy=extract_flac(y);assert fx==fy
                        vo=vn='(none)'
                        if tagged:
                            vx,rx=vendor_of(bx);vy,ry=vendor_of(by)
                            assert vx==b'TRIA-Codec-RS 0.1.7' and vy==b'TRIA-Codec-RS 0.2.4' and rx==ry
                            assert x.count(vx)==1 and x.replace(vx,vy)==y
                            vo,vn=vx.decode(),vy.decode()
                        else:assert x==y
                        wavs=[p.with_suffix('.wav')for p in pair]
                        for b,p,wp in zip((old,new),pair,wavs):checked(b,'decode-flac',p,wp);assert raw_pcm(wp,fs,ch,bits)==pcm and ff_pcm(p,bits)==pcm
                        report['FLAC'].append(dict(fs=fs,ch=ch,bits=bits,tagged=tagged,old_B=len(x),new_B=len(y),old_vendor=vo,new_vendor=vn,whole_bytes_equal=(x==y),frame_bytes_equal=True,metadata_vendor_only=tagged,both_self_PCM_exact=True,both_FFmpeg_PCM_exact=True,PCM_sha256=sha(pcm)))
                src=r/f'mp3{fs}-{ch}.wav';pcm_fixture(src,fs,ch,16)
                for rate in (128,192,320):
                    pair=[r/f'mp3{fs}-{ch}-{rate}-{i}.mp3'for i in (0,1)]
                    for b,p in zip((old,new),pair):checked(b,'encode-mp3',src,p,rate,'--title','TRIA CLI regression')
                    x,y=(p.read_bytes()for p in pair);assert x==y
                    wavs=[p.with_suffix('.wav')for p in pair]
                    for b,p,wp in zip((old,new),pair,wavs):checked(b,'decode-mp3',p,wp)
                    wav0,wav1=(wp.read_bytes()for wp in wavs);assert wav0==wav1
                    q0,q1=(ff_pcm(p,16)for p in pair);assert q0==q1 and len(q1)>0
                    report['MP3'].append(dict(fs=fs,ch=ch,kbps=rate,tagged=True,size_B=len(x),compressed_bytes_exact=True,self_decoded_WAV_exact=True,FFmpeg_decoded_PCM_exact=True,encoded_sha256=sha(x)))
    with a.output.open('x',encoding='utf-8') as f:json.dump(report,f,indent=2);f.write('\n')
    print(f'PASS CLI {len(report["CLI"])} cases; FLAC {len(report["FLAC"])} comparisons; MP3 {len(report["MP3"])} comparisons.')
if __name__=='__main__':main()
