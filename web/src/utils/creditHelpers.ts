// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/utils/creditHelpers.ts
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import type { Crew } from '@server/models/common';
const priorityJobs = [
  'Director',
  'Creator',
  'Screenplay',
  'Writer',
  'Composer',
  'Editor',
  'Producer',
  'Co-Producer',
  'Executive Producer',
  'Animation',
];

export const sortCrewPriority = (crew: Crew[]): Crew[] => {
  return crew
    .filter((person) => priorityJobs.includes(person.job))
    .sort((a, b) => {
      const aScore = priorityJobs.findIndex((job) => job.includes(a.job));
      const bScore = priorityJobs.findIndex((job) => job.includes(b.job));

      return aScore - bScore;
    });
};
