#!/usr/bin/env python3
"""Limited first-byte/RSS scaling probe, not DAC or hardware-RT."""
import sys,os,time,subprocess,tempfile,wave,math,json,threading,re
from pathlib import Path
import numpy as np
B=Path(sys.argv[1]).resolve();dest=Path(sys.argv[2])
results=[]
with tempfile.TemporaryDirectory(prefix='tria_stream_scale_') as ds:
 d=Path(ds)
 for seconds in (1,5):
  n=192000*seconds;t=np.arange(n)/192000
  y=np.rint(np.column_stack((.4*np.sin(2*np.pi*1000*t)+.4*np.sin(2*np.pi*48000*t),.4*np.sin(2*np.pi*1000*t)-.4*np.sin(2*np.pi*48000*t)))*8388607).astype('i4').reshape(-1)&0xffffff
  raw=np.stack((y&255,(y>>8)&255,(y>>16)&255),axis=1).astype('u1').tobytes();w=d/'src.wav';f=d/'src.flac'
  with wave.open(str(w),'wb') as a:a.setparams((2,3,192000,n,'NONE',''));a.writeframes(raw)
  subprocess.run([str(B),'encode-flac',str(w),str(f)],capture_output=True,check=True,timeout=120)
  for mode,args in [('direct',['--rate','48000','--s24le']),('via_mp3',['--via-mp3','128','--rate','48000'])]:
   repeat=3 if seconds==1 else 1
   for attempt in range(repeat):
    start=time.perf_counter()
    p=subprocess.Popen([str(B),'stream-pcm',str(f),*args],stdout=subprocess.PIPE,stderr=subprocess.PIPE,cwd=d)
    hwm=[];rss=[];stopped=threading.Event()
    def monitor():
     while not stopped.is_set():
      try:
       # Process's new executable memory map only; skip pre-exec inherited high-water.
       if Path(f'/proc/{p.pid}/exe').resolve()==B:
        st=Path(f'/proc/{p.pid}/status').read_text()
        for key,seq in [('VmHWM:',hwm),('VmRSS:',rss)]:
         m=re.search(r'^'+key+r'\s+(\d+)',st,re.M)
         if m:seq.append(int(m.group(1)))
      except (FileNotFoundError,ProcessLookupError,PermissionError):pass
      stopped.wait(.002)
    monitor_thread=threading.Thread(target=monitor,daemon=True);monitor_thread.start()
    first=p.stdout.read(1);first_s=time.perf_counter()-start
    size=len(first)
    while True:
     block=p.stdout.read(65536)
     if not block:break
     size+=len(block)
    err=p.stderr.read().decode(errors='replace')
    _,st,rusage=os.wait4(p.pid,0);p.returncode=os.waitstatus_to_exitcode(st);elapsed=time.perf_counter()-start;stopped.set();monitor_thread.join()
    assert p.returncode==0 and size>0
    results.append({'audio_s':seconds,'input_flac_B':f.stat().st_size,'mode':mode,'rep':attempt,'stdout_B':size,'first_byte_wall_s':first_s,'total_wall_s':elapsed,'wait4_ru_maxrss_KiB_including_possible_preexec_inheritance':rusage.ru_maxrss,'observed_post_exec_VmHWM_KiB':max(hwm) if hwm else None,'observed_post_exec_VmRSS_KiB':max(rss) if rss else None,'proc_samples':len(hwm)})
    p.stdout.close();p.stderr.close()
j={'binary':B.name,'results':results,'scope':'single Linux host, first byte includes process startup, no sound device, whole generated fixture, OS scheduler influence; wait4 maxrss may include fork/preexec parent memory; post-exec sampled VmHWM is an observed lower bound on final process peak; no fixed-RAM claim'}
dest.write_text(json.dumps(j,indent=2)+'\n');print(json.dumps(j,indent=2))
