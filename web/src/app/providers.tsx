import type { QueryClient } from '@tanstack/react-query';
import { QueryClientProvider } from '@tanstack/react-query';
import { RouterProvider } from '@tanstack/react-router';
import type * as React from 'react';
import { TooltipProvider } from '@/components/ui/tooltip';
import { IdentitySync } from './identity-sync';
import type { AppRouter } from './router';

export interface AppProvidersProps {
  queryClient: QueryClient;
  router: AppRouter;
  children?: React.ReactNode;
}

export function AppProviders({ queryClient, router, children }: AppProvidersProps) {
  return (
    <QueryClientProvider client={queryClient}>
      <TooltipProvider delayDuration={200}>
        <IdentitySync />
        {children}
        <RouterProvider router={router} />
      </TooltipProvider>
    </QueryClientProvider>
  );
}
