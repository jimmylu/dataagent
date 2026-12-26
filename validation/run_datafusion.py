"""PG解析、规划、执行探针；不代替metric_view编译器测试。"""
import json
import platform
from decimal import Decimal
from datetime import date, datetime
from pathlib import Path
import datafusion
import pyarrow as pa
import yaml
from datafusion import SessionConfig, SessionContext

ROOT = Path(__file__).resolve().parent
CASES = [
 ('integer_division', 'SELECT 5 / 2 AS v', [[2]]),
 ('decimal_sum', 'SELECT CAST(1.25 AS DECIMAL(18,2)) + CAST(2.10 AS DECIMAL(18,2)) AS v', [['3.35']]),
 ('decimal_large', 'SELECT CAST(9007199254740993 AS DECIMAL(20,0)) AS v', [['9007199254740993']]),
 ('pg_cast', "SELECT '42'::INTEGER AS v", [[42]]),
 ('case', 'SELECT CASE WHEN 2 > 1 THEN 7 ELSE 0 END AS v', [[7]]),
 ('quoted_identifier', 'SELECT 7 AS "MixedCase"', [[7]]),
 ('count_distinct_null', 'SELECT COUNT(DISTINCT x) AS v FROM (VALUES (1),(1),(2),(NULL)) t(x)', [[2]]),
 ('empty_aggregates', 'SELECT SUM(x),COUNT(x),COUNT(*) FROM (VALUES (1)) t(x) WHERE false', [[None,0,0]]),
 ('aggregate_filter', 'SELECT SUM(x) FILTER (WHERE x > 1) FROM (VALUES (1),(2),(3)) t(x)', [[5]]),
 ('null_sort', 'SELECT x FROM (VALUES (2),(NULL),(1)) t(x) ORDER BY x NULLS LAST', [[1],[2],[None]]),
 ('cte', 'WITH t AS (SELECT 3 AS x) SELECT x+1 FROM t', [[4]]),
 ('join', 'SELECT a.x,b.y FROM (VALUES (1),(2)) a(x) JOIN (VALUES (2),(3)) b(y) ON a.x=b.y', [[2,2]]),
 ('window', 'SELECT x, SUM(x) OVER (ORDER BY x ROWS BETWEEN UNBOUNDED PRECEDING AND CURRENT ROW) FROM (VALUES (1),(2),(3)) t(x)', [[1,1],[2,3],[3,6]]),
 ('having', 'SELECT k,SUM(v) FROM (VALUES (1,2),(1,3),(2,1)) t(k,v) GROUP BY k HAVING SUM(v)>3', [[1,5]]),
 ('correlated_subquery', 'SELECT x FROM (VALUES (1),(2)) a(x) WHERE EXISTS (SELECT 1 FROM (VALUES (2)) b(y) WHERE b.y=a.x)', [[2]]),
 ('union', 'SELECT 1 AS x UNION ALL SELECT 1 AS x', [[1],[1]]),
 ('date_trunc', "SELECT CAST(date_trunc('day', TIMESTAMP '2026-12-01 12:34:56.123456') AS DATE)", [['2026-12-01']]),
 ('interval', "SELECT CAST(DATE '2026-12-01' + INTERVAL '1 day' AS DATE)", [['2026-12-02']]),
 ('timestamp_microseconds', "SELECT EXTRACT(MICROSECOND FROM TIMESTAMP '2026-12-01 12:34:56.123456')", [[56123456]]),
 ('ilike', "SELECT 'AbC' ILIKE 'a%'", [[True]]),
 ('distinct_on', 'SELECT DISTINCT ON (k) k,v FROM (VALUES (1,2),(1,3)) t(k,v) ORDER BY k,v DESC', [[1,3]]),
 ('grouping_sets', 'SELECT k,SUM(v) FROM (VALUES (1,2),(1,3)) t(k,v) GROUP BY GROUPING SETS ((k),()) ORDER BY k NULLS LAST', [[1,5],[None,5]]),
 ('array_subscript', 'SELECT (ARRAY[10,20])[2]', [[20]]),
 ('json_operator', 'SELECT \'{"a":1}\'::jsonb ->> \'a\'', [['1']]),
 ('unbounded_numeric', 'SELECT CAST(12345678901234567890123456789012345678901 AS NUMERIC)', [['12345678901234567890123456789012345678901']]),
 ('division_zero', 'SELECT 1 / 0', 'error'),
 ('measure_unimplemented', 'SELECT MEASURE(revenue) FROM sales', 'error'),
 ('metric_ddl_unimplemented', 'CREATE VIEW m WITH METRICS LANGUAGE YAML AS $$version: "0.1"$$', 'error'),
 ('invalid_syntax', 'SELECT (1 + )', 'error'),
]

def normalize(v):
 if isinstance(v, Decimal):
  text=format(v,'f')
  return text.rstrip('0').rstrip('.') if '.' in text else text
 if isinstance(v, (date,datetime)): return v.isoformat()
 if isinstance(v, list): return [normalize(x) for x in v]
 if isinstance(v, dict): return {k:normalize(x) for k,x in v.items()}
 return v

def run(ctx, name, sql, expected, origin='query'):
 r={'id':name,'origin':origin,'sql':sql,'expected':expected,'parse':'unknown','plan':'not_run','execute':'not_run'}
 try:
  df=ctx.sql(sql)
  r.update(parse='pass',plan='pass',schema=str(df.schema()),logical_plan=str(df.logical_plan()))
 except Exception as e:
  text=str(e); r['error']=text
  r['parse']='fail' if 'ParserError' in text or 'SQL parser error' in text else 'inferred_pass'
  r['plan']='not_run' if r['parse']=='fail' else 'fail'
  r['verdict']='expected_rejection' if expected=='error' else 'unsupported'
  return r
 try:
  batches=df.collect()
  rows=[]
  for b in batches:
   columns=[c.to_pylist() for c in b.columns]
   rows.extend([[normalize(columns[j][i]) for j in range(b.num_columns)] for i in range(b.num_rows)])
  r.update(execute='pass',rows=rows)
  r['verdict']='match' if rows==expected else ('unasserted' if expected is None else 'mismatch')
 except Exception as e:
  r.update(execute='fail',error=str(e),verdict='expected_rejection' if expected=='error' else 'execution_error')
 return r

def main():
 ctx=SessionContext(SessionConfig().set('datafusion.sql_parser.dialect','PostgreSQL'))
 ctx.register_record_batches('sales',[[pa.record_batch({'region':['east','east','west'],'amount':pa.array([100,200,300],type=pa.int64()),'revenue':[100,200,300]})]])
 results=[run(ctx,*c) for c in CASES]
 doc=yaml.safe_load('''version: "0.1"
source: SELECT region, amount FROM sales
filter: amount > 100
dimensions:
  - name: region_upper
    expr: upper(region)
measures:
  - name: revenue
    expr: sum(amount)
  - name: average
    expr: sum(amount)::numeric / count(*)
''')
 results.append(run(ctx,'yaml_source',doc['source'],[['east',100],['east',200],['west',300]],'yaml.source'))
 results.append(run(ctx,'yaml_filter','SELECT amount FROM sales WHERE '+doc['filter']+' ORDER BY amount',[[200],[300]],'yaml.filter'))
 results.append(run(ctx,'yaml_dimension','SELECT '+doc['dimensions'][0]['expr']+' FROM sales ORDER BY amount',[['EAST'],['EAST'],['WEST']],'yaml.dimension.expr'))
 for m in doc['measures']:
  results.append(run(ctx,'yaml_measure_'+m['name'],'SELECT '+m['expr']+' FROM sales',[[600]] if m['name']=='revenue' else [['200']],'yaml.measure.expr'))
 out={'datafusion_python_version':datafusion.__version__,'pyarrow_version':pa.__version__,'python':platform.python_version(),'dialect':'PostgreSQL','limitations':['Python wheel release is not local 57.0.0-dev source build','Parse outcome inferred from planning diagnostics when planning fails','No implemented MEASURE/metric DDL compiler','Expected values hand authored, not PostgreSQL server differential'],'cases':results}
 (ROOT/'datafusion-results.json').write_text(json.dumps(out,ensure_ascii=False,indent=2))
 for r in results: print(r['id'],r['parse'],r['plan'],r['execute'],r['verdict'],r.get('rows',r.get('error','')))
 print('TOTAL',len(results),'VERSION',datafusion.__version__)
if __name__=='__main__':main()
