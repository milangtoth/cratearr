// Backend-only packages that Seerr's declarations mention, so the frontend
// does not need them installed. Only the fields the UI reads are typed.
declare module 'typeorm';

declare module 'dns-caching' {
  export type DnsStats = Record<string, number>;
  export type DnsEntries = Record<
    string,
    { activeAddress: string; hits: number; misses: number; age: number }
  >;
}
