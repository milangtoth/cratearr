// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/models/Collection.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import type { TmdbCollection } from '@server/api/themoviedb/interfaces';
import type Media from '@server/entity/Media';
import type { MovieResult } from './Search';
export interface Collection {
    id: number;
    name: string;
    overview?: string;
    posterPath?: string;
    backdropPath?: string;
    parts: MovieResult[];
}
export declare const mapCollection: (collection: TmdbCollection, media: Media[]) => Collection;
