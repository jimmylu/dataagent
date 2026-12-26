import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import type { DashboardFilter, FilterValues } from '@/lib/api';
import { selectClass } from './controls';

function isActive(value: string | number | null | undefined): boolean {
  return value !== null && value !== undefined && value !== '';
}

interface FilterControlProps {
  filter: DashboardFilter;
  value: string | number | null;
  onChange: (value: string | number | null) => void;
}

/** 一个筛选的输入：带选项的文本是下拉框，其余按类型给数字或日期输入框。 */
function FilterControl({ filter, value, onChange }: FilterControlProps) {
  const id = `dashboard-filter-${filter.name}`;
  const label = (
    <label htmlFor={id} className="text-xs text-muted-foreground">
      {filter.label}
    </label>
  );

  if (filter.type === 'text' && filter.options && filter.options.length > 0) {
    return (
      <div className="flex flex-col gap-1">
        {label}
        <select
          id={id}
          className={selectClass}
          value={value === null ? '' : String(value)}
          onChange={(event) => onChange(event.target.value === '' ? null : event.target.value)}
        >
          <option value="">全部</option>
          {filter.options.map((option) => (
            <option key={option} value={option}>
              {option}
            </option>
          ))}
        </select>
      </div>
    );
  }

  const type = filter.type === 'number' ? 'number' : filter.type === 'date' ? 'date' : 'text';
  return (
    <div className="flex flex-col gap-1">
      {label}
      <Input
        id={id}
        type={type}
        className="w-40"
        value={value === null ? '' : String(value)}
        onChange={(event) => {
          const raw = event.target.value;
          if (raw === '') {
            onChange(null);
            return;
          }
          if (filter.type === 'number') {
            const parsed = Number(raw);
            onChange(Number.isNaN(parsed) ? null : parsed);
            return;
          }
          onChange(raw);
        }}
      />
    </div>
  );
}

export interface FiltersBarProps {
  filters: readonly DashboardFilter[];
  values: FilterValues;
  onChange: (name: string, value: string | number | null) => void;
  onClear: () => void;
}

/**
 * 仪表盘级筛选：组件 SQL 里用 `$参数名` 引用，改筛选后所有组件按新值重新取数。
 * 没有定义筛选时不占位。
 */
export function FiltersBar({ filters, values, onChange, onClear }: FiltersBarProps) {
  if (filters.length === 0) {
    return null;
  }
  const anyActive = filters.some((filter) => isActive(values[filter.name]));
  return (
    <fieldset className="m-0 flex shrink-0 flex-wrap items-end gap-3 border-0 border-b border-border px-4 py-2">
      <legend className="sr-only">筛选</legend>
      {filters.map((filter) => (
        <FilterControl
          key={filter.name}
          filter={filter}
          value={values[filter.name] ?? null}
          onChange={(value) => onChange(filter.name, value)}
        />
      ))}
      <Button variant="ghost" size="sm" onClick={onClear} disabled={!anyActive}>
        清除筛选
      </Button>
    </fieldset>
  );
}
