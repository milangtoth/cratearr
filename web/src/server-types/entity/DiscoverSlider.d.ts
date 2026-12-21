// Type declarations generated (tsc --emitDeclarationOnly) from Seerr (https://github.com/seerr-team/seerr) server/entity/DiscoverSlider.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.
// Temporary: replaced by types generated from Cratearr's OpenAPI spec (docs/03-architecture.md §11).
import type { DiscoverSliderType } from '@server/constants/discover';
declare class DiscoverSlider {
    static bootstrapSliders(): Promise<void>;
    id: number;
    type: DiscoverSliderType;
    order: number;
    isBuiltIn: boolean;
    enabled: boolean;
    title?: string;
    data?: string;
    createdAt: Date;
    updatedAt: Date;
    constructor(init?: Partial<DiscoverSlider>);
}
export default DiscoverSlider;
