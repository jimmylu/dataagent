#!/usr/bin/env python3
"""Local engine probes. Expectations are handwritten PostgreSQL semantics, not compiler output."""
import json, subprocess, urllib.request, urllib.error, pathlib, time, sys
ROOT=pathlib.Path(__file__).resolve().parent
V='(VALUES (1),(1),(2),(CAST(NULL AS INTEGER))) AS t(x)'
U='(SELECT 1 AS x UNION ALL SELECT 1 UNION ALL SELECT 2 UNION ALL SELECT CAST(NULL AS INTEGER)) AS t'
CASES=[
('integer_division','SELECT 5/2 AS v',[[2]],'SELECT 5 DIV 2 AS v'),
('decimal_add','SELECT CAST(1.25 AS DECIMAL(18,2))+CAST(2.10 AS DECIMAL(18,2)) AS v',[['3.35']],None),
('large_decimal','SELECT CAST(9007199254740993 AS DECIMAL(20,0)) AS v',[['9007199254740993']],None),
('count_distinct',f'SELECT COUNT(DISTINCT x) AS v FROM {V}',[[2]],f'SELECT COUNT(DISTINCT x) AS v FROM {U}'),
('empty_aggregate',f'SELECT SUM(x) AS s, COUNT(x) AS c, COUNT(*) AS n FROM {V} WHERE 1=0',[[None,0,0]],f'SELECT SUM(x) AS s, COUNT(x) AS c, COUNT(*) AS n FROM {U} WHERE 1=0'),
('filter',f'SELECT SUM(x) FILTER (WHERE x>1) AS v FROM {V}',[[2]],f'SELECT SUM(CASE WHEN x>1 THEN x END) AS v FROM {U}'),
('null_sort',f'SELECT x FROM {V} ORDER BY x ASC',[[1],[1],[2],[None]],f'SELECT x FROM {U} ORDER BY x IS NULL, x'),
('case',"SELECT CASE WHEN NULL IS NULL THEN 'yes' ELSE 'no' END AS v",[['yes']],None),
('utc_trunc',"SELECT date_trunc('day', TIMESTAMP '2024-03-31 23:30:00') AS v",[['2024-03-31 00:00:00']],"SELECT date_trunc(CAST('2024-03-31 23:30:00' AS DATETIME), 'day') AS v"),
('utc_offset',"SELECT TIMESTAMP WITH TIME ZONE '2024-03-31 23:30:00+02:00' AT TIME ZONE 'UTC' AS v",[['2024-03-31 21:30:00']],"SELECT CONVERT_TZ('2024-03-31 23:30:00', '+02:00', '+00:00') AS v"),
('cte_join_window','WITH a AS (SELECT 1 AS x UNION ALL SELECT 2 AS x), b AS (SELECT 2 AS x) SELECT a.x, ROW_NUMBER() OVER (ORDER BY a.x) AS rn FROM a LEFT JOIN b ON a.x=b.x ORDER BY a.x',[[1,1],[2,2]],None)]
def http(url, body=None):
 req=urllib.request.Request(url,data=json.dumps(body).encode() if body else None,headers={'Content-Type':'application/json'})
 try:
  with urllib.request.urlopen(req,timeout=40) as r:return r.status,r.read().decode()
 except urllib.error.HTTPError as e:return e.code,e.read().decode()
def run(engine,sql,default=False):
 if engine=='doris':
  p=subprocess.run(['docker','exec','mv-validation-doris','mysql','-h127.0.0.1','-P9030','-uroot','--batch','--raw','-e',"SET time_zone='+00:00'; "+sql],capture_output=True,text=True,timeout=50)
  return {'returncode':p.returncode,'stdout':p.stdout,'stderr':p.stderr}
 if engine=='druid':
  context={'sqlTimeZone':'UTC','sqlEnableWindowing':True}
  if not default:context.update(useApproximateCountDistinct=False,useApproximateTopN=False)
  status,text=http('http://127.0.0.1:18082/druid/v2/sql',{'query':sql,'context':context,'resultFormat':'array','header':False})
  return {'status':status,'body':text,'context':context}
 req=urllib.request.Request('http://127.0.0.1:18080/v1/statement',data=sql.encode(),headers={'X-Presto-User':'validation','X-Presto-Time-Zone':'UTC'})
 with urllib.request.urlopen(req,timeout=40) as r:pages=[json.loads(r.read())]
 while pages[-1].get('nextUri'):
  uri=pages[-1]['nextUri'].replace('http://localhost:8080','http://127.0.0.1:18080')
  with urllib.request.urlopen(uri,timeout=40) as r:pages.append(json.loads(r.read()))
 return {'pages':pages}
def main():
 engine=sys.argv[1]; results=[]
 for name,sql,expected,adapted in CASES:
  variants=[('pg_input',sql)]
  if adapted and engine=='doris':variants.append(('handwritten_adapter',adapted))
  if name=='utc_offset' and engine=='presto':variants.append(('handwritten_adapter',"SELECT TIMESTAMP '2024-03-31 23:30:00 +02:00' AT TIME ZONE 'UTC' AS v"))
  if name=='utc_trunc' and engine=='druid':variants.append(('handwritten_adapter',"SELECT TIME_FLOOR(TIMESTAMP '2024-03-31 23:30:00', 'P1D', NULL, 'UTC') AS v"))
  if engine=='doris' and name=='null_sort':variants.append(('native_defaults',f'SELECT x FROM {U} ORDER BY x ASC'))
  if engine=='druid' and name in ('count_distinct','filter'):
   variants.append(('handwritten_adapter',sql.replace(V,'(SELECT NULLIF(y,3) AS x FROM (VALUES (1),(1),(2),(3)) AS v(y)) AS t')))
  if engine=='druid' and name=='utc_offset':variants.append(('handwritten_adapter',"SELECT TIME_PARSE('2024-03-31T23:30:00+02:00') AS v"))
  if engine=='druid' and name=='cte_join_window':variants.append(('handwritten_adapter','WITH a AS (SELECT x FROM (VALUES (1),(2)) AS t(x)), b AS (SELECT 2 AS x) SELECT a.x, ROW_NUMBER() OVER (ORDER BY a.x) AS rn FROM a LEFT JOIN b ON a.x=b.x ORDER BY a.x'))
  for variant,query in variants:
   record={'case':name,'variant':variant,'sql':query,'expected_pg_rows':expected}
   try:record['response']=run(engine,query)
   except Exception as e:record['transport_error']=str(e)
   results.append(record)
   if engine=='druid' and name=='count_distinct' and variant=='handwritten_adapter':
    results.append({'case':name,'variant':'handwritten_adapter_native_defaults','sql':query,'expected_pg_rows':expected,'response':run(engine,query,True)})
  if engine=='druid' and name in ('count_distinct','null_sort'):
   record={'case':name,'variant':'native_defaults','sql':sql,'expected_pg_rows':expected}
   try:record['response']=run(engine,sql,True)
   except Exception as e:record['transport_error']=str(e)
   results.append(record)
 (ROOT/'raw'/f'{engine}-queries.json').write_text(json.dumps(results,indent=2))
 print(json.dumps(results,indent=2))
if __name__=='__main__':main()
