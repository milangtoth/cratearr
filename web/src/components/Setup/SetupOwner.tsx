import Alert from '@app/components/Common/Alert';
import Button from '@app/components/Common/Button';
import SensitiveInput from '@app/components/Common/SensitiveInput';
import defineMessages from '@app/utils/defineMessages';
import axios from 'axios';
import { Field, Form, Formik } from 'formik';
import { useState } from 'react';
import { useIntl } from 'react-intl';
import validator from 'validator';
import * as Yup from 'yup';

const messages = defineMessages('components.Setup.SetupOwner', {
  title: 'Create the owner account',
  description:
    'You sign in with this account and its password. It keeps working when Jellyfin or your sign-in provider is down, so store the password somewhere safe.',
  email: 'Email Address',
  username: 'Display Name',
  password: 'Password',
  confirmPassword: 'Confirm Password',
  create: 'Create Account',
  creating: 'Creating…',
  failed: 'Something went wrong while creating the account.',
  validationEmail: 'You must provide a valid email address',
  validationPassword: 'Password is too short; should be 8 characters minimum',
  validationConfirm: 'Passwords must match',
});

const SetupOwner = ({ onCreated }: { onCreated: () => void }) => {
  const intl = useIntl();
  const [error, setError] = useState<string | null>(null);

  const schema = Yup.object().shape({
    email: Yup.string()
      .required(intl.formatMessage(messages.validationEmail))
      .test('email', intl.formatMessage(messages.validationEmail), (value) =>
        validator.isEmail(value ?? '', { require_tld: false })
      ),
    password: Yup.string()
      .required(intl.formatMessage(messages.validationPassword))
      .min(8, intl.formatMessage(messages.validationPassword)),
    confirmPassword: Yup.string().oneOf(
      [Yup.ref('password')],
      intl.formatMessage(messages.validationConfirm)
    ),
  });

  return (
    <Formik
      initialValues={{
        email: '',
        username: '',
        password: '',
        confirmPassword: '',
      }}
      validationSchema={schema}
      onSubmit={async ({ email, username, password }) => {
        try {
          await axios.post('/api/v1/setup/owner', {
            email,
            username: username || null,
            password,
          });
          onCreated();
        } catch (e) {
          setError(
            (axios.isAxiosError(e) && e.response?.data?.message) ||
              intl.formatMessage(messages.failed)
          );
        }
      }}
    >
      {({ errors, touched, isSubmitting, isValid }) => (
        <Form className="p-2">
          <h3 className="heading">{intl.formatMessage(messages.title)}</h3>
          <p className="description">
            {intl.formatMessage(messages.description)}
          </p>
          {error && (
            <div className="mt-6">
              <Alert title={error} type="error" />
            </div>
          )}
          <div className="section">
            <div className="form-row">
              <label htmlFor="email" className="text-label">
                {intl.formatMessage(messages.email)}
                <span className="label-required">*</span>
              </label>
              <div className="form-input-area">
                <div className="form-input-field">
                  <Field
                    id="email"
                    name="email"
                    type="text"
                    inputMode="email"
                    autoComplete="username"
                  />
                </div>
                {errors.email && touched.email && (
                  <div className="error">{errors.email}</div>
                )}
              </div>
            </div>
            <div className="form-row">
              <label htmlFor="username" className="text-label">
                {intl.formatMessage(messages.username)}
              </label>
              <div className="form-input-area">
                <div className="form-input-field">
                  <Field
                    id="username"
                    name="username"
                    type="text"
                    autoComplete="nickname"
                  />
                </div>
              </div>
            </div>
            {(['password', 'confirmPassword'] as const).map((name) => (
              <div className="form-row" key={name}>
                <label htmlFor={name} className="text-label">
                  {intl.formatMessage(messages[name])}
                  <span className="label-required">*</span>
                </label>
                <div className="form-input-area">
                  <div className="form-input-field">
                    <SensitiveInput
                      as="field"
                      id={name}
                      name={name}
                      type="password"
                      autoComplete="new-password"
                    />
                  </div>
                  {errors[name] && touched[name] && (
                    <div className="error">{errors[name]}</div>
                  )}
                </div>
              </div>
            ))}
            <div className="actions">
              <div className="flex justify-end">
                <Button
                  buttonType="primary"
                  type="submit"
                  disabled={isSubmitting || !isValid}
                >
                  {intl.formatMessage(
                    isSubmitting ? messages.creating : messages.create
                  )}
                </Button>
              </div>
            </div>
          </div>
        </Form>
      )}
    </Formik>
  );
};

export default SetupOwner;
