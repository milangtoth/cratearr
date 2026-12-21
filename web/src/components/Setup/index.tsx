// Copied and adapted from Seerr (https://github.com/seerr-team/seerr) src/components/Setup/index.tsx
// Copyright (c) 2020 sct and Seerr contributors. MIT License. See THIRD_PARTY_LICENSES.md.

import Button from '@app/components/Common/Button';
import PageTitle from '@app/components/Common/PageTitle';
import LanguagePicker from '@app/components/Layout/LanguagePicker';
import LocalLogin from '@app/components/Login/LocalLogin';
import SettingsLogin from '@app/components/Settings/SettingsLogin';
import SettingsServices from '@app/components/Settings/SettingsServices';
import SetupOwner from '@app/components/Setup/SetupOwner';
import SetupSteps from '@app/components/Setup/SetupSteps';
import useLocale from '@app/hooks/useLocale';
import useSettings from '@app/hooks/useSettings';
import { useUser } from '@app/hooks/useUser';
import defineMessages from '@app/utils/defineMessages';
import axios from 'axios';
import Image from 'next/image';
import { useRouter } from 'next/router';
import { useEffect, useState } from 'react';
import { useIntl } from 'react-intl';
import { mutate } from 'swr';

const messages = defineMessages('components.Setup', {
  setup: 'Setup',
  stepOwner: 'Create Owner',
  stepLidarr: 'Connect Lidarr',
  stepLogin: 'Sign-In Methods',
  back: 'Go back',
  continue: 'Continue',
  finish: 'Finish Setup',
});

const Setup = () => {
  const intl = useIntl();
  const router = useRouter();
  const { locale } = useLocale();
  const { currentSettings } = useSettings();
  const { user, revalidate } = useUser();
  const [settingsStep, setSettingsStep] = useState<2 | 3>(2);
  // Setup can be left and continued, so the first step depends on the server.
  const currentStep = user ? settingsStep : 1;

  const finishSetup = async () => {
    await axios.post('/api/v1/settings/main', { locale });
    await axios.post('/api/v1/settings/initialize');
    await mutate('/api/v1/settings/public');
  };

  useEffect(() => {
    if (currentSettings.initialized) {
      router.push('/');
    }
  }, [currentSettings.initialized, router]);

  if (currentSettings.initialized) return <></>;

  const steps = [messages.stepOwner, messages.stepLidarr, messages.stepLogin];

  return (
    <div className="relative flex min-h-screen flex-col justify-center bg-gray-900 py-12">
      <PageTitle title={intl.formatMessage(messages.setup)} />
      <div className="absolute right-4 top-4 z-50">
        <LanguagePicker />
      </div>
      <div className="relative z-40 px-4 sm:mx-auto sm:w-full sm:max-w-4xl">
        <div className="relative mb-10 h-48 max-w-full sm:mx-auto sm:h-64 sm:max-w-md">
          <Image src="/logo_stacked.svg" alt="Logo" fill />
        </div>
        <nav className="relative z-50">
          <ul className="divide-y divide-gray-600 rounded-md border border-gray-600 bg-gray-800/50 md:flex md:divide-y-0">
            {steps.map((step, index) => (
              <SetupSteps
                key={step.id}
                stepNumber={index + 1}
                description={intl.formatMessage(step)}
                active={currentStep === index + 1}
                completed={currentStep > index + 1}
                isLastStep={index === steps.length - 1}
              />
            ))}
          </ul>
        </nav>
        <div className="mt-10 w-full rounded-md border border-gray-600 bg-gray-800/50 p-4 text-white">
          {currentStep === 1 &&
            (currentSettings.ownerCreated ? (
              <div className="mx-auto max-w-md p-4">
                <LocalLogin revalidate={revalidate} />
              </div>
            ) : (
              <SetupOwner
                onCreated={() => {
                  revalidate();
                  mutate('/api/v1/settings/public');
                }}
              />
            ))}
          {currentStep === 2 && (
            <div className="p-2">
              <SettingsServices />
              <div className="actions">
                <div className="flex justify-end">
                  <Button
                    buttonType="primary"
                    onClick={() => setSettingsStep(3)}
                  >
                    {intl.formatMessage(messages.continue)}
                  </Button>
                </div>
              </div>
            </div>
          )}
          {currentStep === 3 && (
            <div className="p-2">
              <SettingsLogin
                submitLabel={intl.formatMessage(messages.finish)}
                onSaved={finishSetup}
              />
              <Button className="mt-4" onClick={() => setSettingsStep(2)}>
                {intl.formatMessage(messages.back)}
              </Button>
            </div>
          )}
        </div>
      </div>
    </div>
  );
};

export default Setup;
