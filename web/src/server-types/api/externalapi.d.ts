// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/api/externalapi.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import type { CacheStore } from '@server/lib/cache';
import type { AxiosInstance, AxiosRequestConfig } from 'axios';
export interface ExternalAPIOptions {
    nodeCache?: CacheStore;
    headers?: Record<string, unknown>;
    timeout?: number;
    rateLimit?: {
        maxRPS: number;
        maxRequests: number;
    };
}
declare class ExternalAPI {
    protected axios: AxiosInstance;
    private baseUrl;
    private cache?;
    constructor(baseUrl: string, params: Record<string, unknown>, options?: ExternalAPIOptions);
    protected get<T>(endpoint: string, config?: AxiosRequestConfig, ttl?: number, options?: {
        cache?: CacheStore;
        transform?: (data: T) => T;
    }): Promise<T>;
    protected post<T>(endpoint: string, data?: Record<string, unknown>, config?: AxiosRequestConfig, ttl?: number): Promise<T>;
    protected getRolling<T>(endpoint: string, config?: AxiosRequestConfig, ttl?: number): Promise<T>;
    protected removeCache(endpoint: string, options?: Record<string, unknown>): void;
    private serializeCacheKey;
}
export default ExternalAPI;
