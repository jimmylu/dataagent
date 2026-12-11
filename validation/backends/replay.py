#!/usr/bin/env python3
"""Replay stored SQL, including supplementary probes. Print fresh raw responses.
Usage: python3 -I replay.py druid raw/druid-supplementary.json
Input path is explicit. Does not overwrite original evidence.
"""
import importlib.util,json,pathlib,sys
spec=importlib.util.spec_from_file_location('backend_probe',pathlib.Path(__file__).with_name('run.py'))
probe=importlib.util.module_from_spec(spec);spec.loader.exec_module(probe)
for record in json.loads(pathlib.Path(sys.argv[2]).read_text()):
 default=record.get('native_defaults','native_defaults' in record.get('variant',''))
 result={k:v for k,v in record.items() if k not in ('response','transport_error')}
 try:result['response']=probe.run(sys.argv[1],record['sql'],default)
 except Exception as e:result['transport_error']=str(e)
 print(json.dumps(result))
