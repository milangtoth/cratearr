// Not a `reference types` line: TypeScript lowercases those names, so this file
// would only be found on macOS and Windows.
import 'vite/types/importMeta.d.ts';

declare global {
  interface ImportMetaEnv {
    /** `1` serves fixtures from src/mocks instead of calling the backend */
    readonly VITE_MOCK?: string;
  }
}
