/// <reference types="vite/types/importMeta.d.ts" />

interface ImportMetaEnv {
  /** `1` serves fixtures from src/mocks instead of calling the backend */
  readonly VITE_MOCK?: string;
}
