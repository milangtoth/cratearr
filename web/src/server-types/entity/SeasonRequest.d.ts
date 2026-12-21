// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/entity/SeasonRequest.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import { MediaRequestStatus } from '@server/constants/media';
import { MediaRequest } from './MediaRequest';
declare class SeasonRequest {
    id: number;
    seasonNumber: number;
    status: MediaRequestStatus;
    request: MediaRequest;
    createdAt: Date;
    updatedAt: Date;
    constructor(init?: Partial<SeasonRequest>);
}
export default SeasonRequest;
