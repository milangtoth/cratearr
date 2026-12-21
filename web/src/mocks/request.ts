export interface MockRequest {
  url: URL;
  body: unknown;
  /** `:name` segments of the key */
  params: Record<string, string>;
}

const failure = Symbol('mock failure');

/** Answer with this status */
export const mockError = (status: number) => ({ [failure]: status });

export const failureOf = (answer: unknown): number | undefined =>
  answer && typeof answer === 'object' && failure in answer
    ? (answer as { [failure]: number })[failure]
    : undefined;
