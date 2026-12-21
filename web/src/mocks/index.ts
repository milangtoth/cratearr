/**
 * In-browser API fixtures (`pnpm dev:mock`), so the UI runs without a backend.
 * Unlisted endpoints answer 404 and log a warning.
 *
 * A key is `/path` for GET or `method /path` for the others, and may hold
 * `:name` segments. A function gets the request and answers differently each
 * time; `mockError(status)` makes it fail.
 */
import axios, { AxiosError, type AxiosAdapter } from 'axios';
import { fixtures } from './fixtures';
import { failureOf, type MockRequest } from './request';

const patterns = Object.keys(fixtures)
  .filter((key) => key.includes(':'))
  .map((key) => {
    const [method, path] = key.startsWith('/')
      ? ['get', key]
      : (key.split(' ') as [string, string]);
    return {
      key,
      method,
      regExp: new RegExp(`^${path.replace(/:\w+/g, '([^/]+)')}$`),
      names: [...path.matchAll(/:(\w+)/g)].map((match) => match[1]),
    };
  });

const find = (method: string, pathname: string) => {
  const key = method === 'get' ? pathname : `${method} ${pathname}`;
  if (key in fixtures) {
    return { fixture: fixtures[key], params: {} };
  }
  for (const pattern of patterns) {
    const match = pattern.method === method && pattern.regExp.exec(pathname);
    if (match) {
      return {
        fixture: fixtures[pattern.key],
        params: Object.fromEntries(
          pattern.names.map((name, i) => [
            name,
            decodeURIComponent(match[i + 1]),
          ])
        ),
      };
    }
  }
  return { fixture: method === 'get' ? undefined : {}, params: {} };
};

const mockAdapter: AxiosAdapter = async (config) => {
  const method = (config.method ?? 'get').toLowerCase();
  const url = new URL(config.url ?? '', window.location.origin);
  const { fixture, params } = find(method, url.pathname);
  let body: unknown;
  if (typeof config.data === 'string' && config.data) {
    try {
      body = JSON.parse(config.data);
    } catch {
      body = undefined;
    }
  }
  const request: MockRequest = { url, body, params };
  const answer = typeof fixture === 'function' ? fixture(request) : fixture;
  const status = failureOf(answer) ?? (answer === undefined ? 404 : 200);
  const response = {
    data: status === 200 ? answer : { message: 'Not mocked' },
    status,
    statusText: status === 200 ? 'OK' : 'Error',
    headers: {},
    config,
  };

  if (status !== 200) {
    if (answer === undefined) {
      // eslint-disable-next-line no-console
      console.warn(
        `[mock] no fixture for ${method.toUpperCase()} ${url.pathname}`
      );
    }
    throw new AxiosError(
      `Request failed with status code ${status}`,
      status < 500 ? AxiosError.ERR_BAD_REQUEST : AxiosError.ERR_BAD_RESPONSE,
      config,
      null,
      response
    );
  }
  return response;
};

export const installMocks = (): void => {
  axios.defaults.adapter = mockAdapter;
};
