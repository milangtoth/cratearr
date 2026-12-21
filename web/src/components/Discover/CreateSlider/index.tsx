// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/components/Discover/CreateSlider/index.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import Button from '@app/components/Common/Button';
import SliderFor from '@app/components/Discover/SliderFor';
import { sliderTypeName } from '@app/components/Discover/constants';
import useDebouncedState from '@app/hooks/useDebouncedState';
import useSettings from '@app/hooks/useSettings';
import useToasts from '@app/hooks/useToasts';
import globalMessages from '@app/i18n/globalMessages';
import {
  SliderType,
  customSliderTypes,
  type DiscoverGenre,
  type DiscoverSlider,
  type LastfmTag,
} from '@app/types/discover';
import defineMessages from '@app/utils/defineMessages';
import { ArrowDownOnSquareIcon } from '@heroicons/react/24/outline';
import axios from 'axios';
import { Field, Form, Formik } from 'formik';
import { useId } from 'react';
import { useIntl } from 'react-intl';
import useSWR from 'swr';
import * as Yup from 'yup';

const messages = defineMessages('components.Discover.CreateSlider', {
  addsuccess: 'Created the slider.',
  addfail: 'Failed to create the slider.',
  editsuccess: 'Saved the slider.',
  editfail: 'Failed to save the slider.',
  slidernameplaceholder: 'Slider name',
  providetitle: 'Provide a title.',
  providedata: 'Provide a value.',
  type: 'Type',
  title: 'Title',
  genre: 'Genre',
  tag: 'Last.fm tag',
  query: 'Search query',
  preview: 'Preview',
  chooseGenre: 'Choose a genre',
  create: 'Create Slider',
});

interface CreateSliderProps {
  /** Called once the server has the slider */
  onDone: () => void;
  /** Edit this slider instead of creating one */
  slider?: DiscoverSlider;
}

interface Values {
  type: number;
  title: string;
  data: string;
}

const CreateSlider = ({ onDone, slider }: CreateSliderProps) => {
  const intl = useIntl();
  const { addToast } = useToasts();
  const { currentSettings } = useSettings();
  const id = useId();
  const { data: genres } = useSWR<DiscoverGenre[]>('/api/v1/discover/genres');
  const { data: tags } = useSWR<LastfmTag[]>(
    currentSettings.lastfmEnabled ? '/api/v1/discover/lastfm/tags' : null
  );
  const [, previewData, setPreviewData] = useDebouncedState(
    slider?.data ?? '',
    500
  );

  const types = customSliderTypes.filter(
    (type) => type !== SliderType.LASTFM_TAG || currentSettings.lastfmEnabled
  );
  const schema = Yup.object().shape({
    title: Yup.string()
      .trim()
      .required(intl.formatMessage(messages.providetitle)),
    data: Yup.string()
      .trim()
      .required(intl.formatMessage(messages.providedata)),
  });

  const submit = async (values: Values) => {
    const body = {
      title: values.title.trim(),
      data: values.data.trim(),
    };
    try {
      if (slider) {
        await axios.put(`/api/v1/settings/discover/${slider.id}`, body);
      } else {
        await axios.post('/api/v1/settings/discover/add', {
          type: values.type,
          ...body,
        });
      }
      addToast(
        intl.formatMessage(slider ? messages.editsuccess : messages.addsuccess),
        { appearance: 'success', autoDismiss: true }
      );
      onDone();
    } catch {
      addToast(
        intl.formatMessage(slider ? messages.editfail : messages.addfail),
        { appearance: 'error', autoDismiss: true }
      );
    }
  };

  return (
    <Formik<Values>
      initialValues={{
        type: slider?.type ?? SliderType.GENRE_ALBUMS,
        title: slider?.title ?? '',
        data: slider?.data ?? '',
      }}
      validationSchema={schema}
      onSubmit={submit}
    >
      {({ values, errors, touched, isSubmitting, setFieldValue }) => {
        const isGenre =
          values.type === SliderType.GENRE_ALBUMS ||
          values.type === SliderType.GENRE_ARTISTS;
        const dataLabel = isGenre
          ? messages.genre
          : values.type === SliderType.LASTFM_TAG
            ? messages.tag
            : messages.query;
        const hasPreview = !!previewData.trim() && !errors.data;

        return (
          <Form className="space-y-4">
            <div className="grid gap-4 sm:grid-cols-3">
              {!slider && (
                <div>
                  <label htmlFor={`${id}-type`}>
                    {intl.formatMessage(messages.type)}
                  </label>
                  <Field
                    as="select"
                    id={`${id}-type`}
                    name="type"
                    onChange={(e: React.ChangeEvent<HTMLSelectElement>) => {
                      setFieldValue('type', Number(e.target.value));
                      setFieldValue('data', '');
                      setPreviewData('');
                    }}
                  >
                    {types.map((type) => (
                      <option key={type} value={type}>
                        {sliderTypeName(intl, type)}
                      </option>
                    ))}
                  </Field>
                </div>
              )}
              <div>
                <label htmlFor={`${id}-title`}>
                  {intl.formatMessage(messages.title)}
                </label>
                <Field
                  id={`${id}-title`}
                  name="title"
                  type="text"
                  placeholder={intl.formatMessage(
                    messages.slidernameplaceholder
                  )}
                  aria-invalid={!!(errors.title && touched.title)}
                  aria-describedby={`${id}-title-error`}
                />
                {errors.title && touched.title && (
                  <div id={`${id}-title-error`} className="error">
                    {errors.title}
                  </div>
                )}
              </div>
              <div>
                <label htmlFor={`${id}-data`}>
                  {intl.formatMessage(dataLabel)}
                </label>
                {isGenre ? (
                  <Field
                    as="select"
                    id={`${id}-data`}
                    name="data"
                    aria-invalid={!!(errors.data && touched.data)}
                    aria-describedby={`${id}-data-error`}
                    onChange={(e: React.ChangeEvent<HTMLSelectElement>) => {
                      setFieldValue('data', e.target.value);
                      setPreviewData(e.target.value);
                    }}
                  >
                    <option value="">
                      {intl.formatMessage(messages.chooseGenre)}
                    </option>
                    {(genres ?? []).map((genre) => (
                      <option key={genre.id} value={String(genre.id)}>
                        {genre.name}
                      </option>
                    ))}
                  </Field>
                ) : (
                  <>
                    <Field
                      id={`${id}-data`}
                      name="data"
                      type="text"
                      list={`${id}-tags`}
                      aria-invalid={!!(errors.data && touched.data)}
                      aria-describedby={`${id}-data-error`}
                      onChange={(e: React.ChangeEvent<HTMLInputElement>) => {
                        setFieldValue('data', e.target.value);
                        setPreviewData(e.target.value);
                      }}
                    />
                    {values.type === SliderType.LASTFM_TAG && (
                      <datalist id={`${id}-tags`}>
                        {(tags ?? []).map((tag) => (
                          <option key={tag.name} value={tag.name} />
                        ))}
                      </datalist>
                    )}
                  </>
                )}
                {errors.data && touched.data && (
                  <div id={`${id}-data-error`} className="error">
                    {errors.data}
                  </div>
                )}
              </div>
            </div>
            <div className="flex justify-end">
              <Button
                buttonType="primary"
                type="submit"
                disabled={isSubmitting}
              >
                <ArrowDownOnSquareIcon />
                <span>
                  {slider
                    ? intl.formatMessage(globalMessages.save)
                    : intl.formatMessage(messages.create)}
                </span>
              </Button>
            </div>
            {hasPreview && (
              <div
                className="border-t border-gray-700 pt-2"
                aria-label={intl.formatMessage(messages.preview)}
                role="group"
              >
                <div className="text-sm font-bold text-gray-400">
                  {intl.formatMessage(messages.preview)}
                </div>
                <SliderFor
                  key={`${values.type}-${previewData}`}
                  slider={{
                    id: -1,
                    type: values.type,
                    title: values.title.trim() || null,
                    data: previewData.trim(),
                  }}
                  editing
                />
              </div>
            )}
          </Form>
        );
      }}
    </Formik>
  );
};

export default CreateSlider;
