// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/entity/Season.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import { MediaStatus } from '@server/constants/media';
import Media from './Media';
declare class Season {
    id: number;
    seasonNumber: number;
    status: MediaStatus;
    status4k: MediaStatus;
    media: Promise<Media>;
    createdAt: Date;
    updatedAt: Date;
    constructor(init?: Partial<Season>);
}
export default Season;
