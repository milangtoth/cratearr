import type { AvailableLocale } from '@server/types/languages';

export type Messages = Record<string, string>;

const files = import.meta.glob<Messages>('./locale/*.json', {
  import: 'default',
});

// The locales whose file name is not just the code with `-` as `_`
const FILE_NAMES: Partial<Record<AvailableLocale, string>> = {
  'zh-CN': 'zh_Hans',
  'zh-TW': 'zh_Hant',
};

export const loadLocaleData = (locale: AvailableLocale): Promise<Messages> => {
  const name = FILE_NAMES[locale] ?? locale.replace('-', '_');
  const load = files[`./locale/${name}.json`] ?? files['./locale/en.json'];
  return load();
};
