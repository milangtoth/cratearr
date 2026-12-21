// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/interfaces/api/personInterfaces.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import type { PersonCreditCast, PersonCreditCrew } from '@server/models/Person';
export interface PersonCombinedCreditsResponse {
    id: number;
    cast: PersonCreditCast[];
    crew: PersonCreditCrew[];
}
