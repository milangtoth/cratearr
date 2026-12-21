// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/interfaces/api/plexInterfaces.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import type { PlexSettings } from '@server/lib/settings';
export interface PlexStatus {
    settings: PlexSettings;
    status: number;
    message: string;
}
export interface PlexConnection {
    protocol: string;
    address: string;
    port: number;
    uri: string;
    local: boolean;
    status?: number;
    message?: string;
}
export interface PlexDevice {
    name: string;
    product: string;
    productVersion: string;
    platform: string;
    platformVersion: string;
    device: string;
    clientIdentifier: string;
    createdAt: Date;
    lastSeenAt: Date;
    provides: string[];
    owned: boolean;
    accessToken?: string;
    publicAddress?: string;
    httpsRequired?: boolean;
    synced?: boolean;
    relay?: boolean;
    dnsRebindingProtection?: boolean;
    natLoopbackSupported?: boolean;
    publicAddressMatches?: boolean;
    presence?: boolean;
    ownerID?: string;
    home?: boolean;
    sourceTitle?: string;
    connection: PlexConnection[];
}
