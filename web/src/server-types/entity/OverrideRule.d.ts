// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/entity/OverrideRule.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
declare class OverrideRule {
    id: number;
    radarrServiceId?: number;
    sonarrServiceId?: number;
    users?: string;
    genre?: string;
    language?: string;
    keywords?: string;
    profileId?: number;
    rootFolder?: string;
    tags?: string;
    createdAt: Date;
    updatedAt: Date;
    constructor(init?: Partial<OverrideRule>);
}
export default OverrideRule;
