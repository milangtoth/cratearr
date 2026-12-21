// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/interfaces/api/serviceInterfaces.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import type { QualityProfile, RootFolder, Tag } from '@server/api/servarr/base';
import type { LanguageProfile } from '@server/api/servarr/sonarr';
export interface ServiceCommonServer {
    id: number;
    name: string;
    is4k: boolean;
    isDefault: boolean;
    activeProfileId: number;
    activeDirectory: string;
    activeLanguageProfileId?: number;
    activeAnimeProfileId?: number;
    activeAnimeDirectory?: string;
    activeAnimeLanguageProfileId?: number;
    activeTags: number[];
    activeAnimeTags?: number[];
}
export interface ServiceCommonServerWithDetails {
    server: ServiceCommonServer;
    profiles: QualityProfile[];
    rootFolders: Partial<RootFolder>[];
    languageProfiles?: LanguageProfile[];
    tags: Tag[];
}
