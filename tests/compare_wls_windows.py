#!/usr/bin/env python3
"""Compare regenerated and older numerical window arrays, generating no audio."""
import argparse,json,re,sys,hashlib
from pathlib import Path
import numpy as np
p=argparse.ArgumentParser()
p.add_argument('old_tables',type=Path);p.add_argument('new_tables',type=Path);p.add_argument('--output',type=Path,required=True)
args=p.parse_args()
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'tools'))
from generate_wls_window import evaluate_window,design_wls_proto_half
def arr(p):
 return np.array([float(x) for x in re.findall(r'[-+]?\d+\.\d+e[-+]\d+',re.search(r'const WLS_PROTO_HALF: \[f64; 256\] = \[(.*?)\];',p.read_text(),re.S).group(1))])
a,b,c=arr(args.old_tables),arr(args.new_tables),design_wls_proto_half()
assert a.shape==b.shape==c.shape==(256,)
out=dict(numpy_version=np.__version__,coeffs=256,changed_old_new=int(np.sum(a!=b)),old_new_max_abs=float(np.max(abs(a-b))),old_new_rel_L2=float(np.linalg.norm(a-b)/np.linalg.norm(a)),generator_new_max_abs=float(np.max(abs(c-b))),generator_new_exact_f64_count=int(np.sum(c==b)),old_metrics=evaluate_window(a),new_metrics=evaluate_window(b))
assert out['generator_new_max_abs']<=1e-11
with args.output.open('x')as f:json.dump(out,f,indent=2);f.write('\n')
