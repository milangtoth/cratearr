/**
 * In-browser API fixtures (`pnpm dev:mock`), so the UI runs without a backend.
 * Unlisted endpoints answer 404 and log a warning.
 */
import axios, { AxiosError, type AxiosAdapter } from 'axios';
import { fixtures } from './fixtures';

const mockAdapter: AxiosAdapter = async (config) => {
  const method = (config.method ?? 'get').toLowerCase();
  const { pathname } = new URL(config.url ?? '', window.location.origin);
  const fixture =
    method === 'get'
      ? fixtures[pathname]
      : (fixtures[`${method} ${pathname}`] ?? {});
  // A function answers differently each time
  const body = typeof fixture === 'function' ? fixture() : fixture;
  const response = {
    data: body ?? { message: 'Not mocked' },
    status: body === undefined ? 404 : 200,
    statusText: body === undefined ? 'Not Found' : 'OK',
    headers: {},
    config,
  };

  if (body === undefined) {
    // eslint-disable-next-line no-console
    console.warn(`[mock] no fixture for ${method.toUpperCase()} ${pathname}`);
    throw new AxiosError(
      'Request failed with status code 404',
      AxiosError.ERR_BAD_REQUEST,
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
