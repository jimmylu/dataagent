import type { UseFormReturn } from 'react-hook-form';
import { FormProvider } from 'react-hook-form';
import type { AgentDefinition } from '@/lib/api';
import { AssetsSection } from './assets-section';
import { BasicsSection } from './basics-section';
import { BenchmarksSection } from './benchmarks-section';
import { ExamplesSection } from './examples-section';
import { KnowledgeSection } from './knowledge-section';
import { TablesSection } from './tables-section';

export interface DefinitionFormProps {
  form: UseFormReturn<AgentDefinition>;
}

/** 定义的配置表单：全部字段，按「基本信息、表、知识库、示例、可信资产、基准题」分区。 */
export function DefinitionForm({ form }: DefinitionFormProps) {
  return (
    <FormProvider {...form}>
      <div className="flex min-w-0 flex-col gap-4">
        <BasicsSection />
        <TablesSection />
        <KnowledgeSection />
        <ExamplesSection />
        <AssetsSection />
        <BenchmarksSection />
      </div>
    </FormProvider>
  );
}
