/**
 * @file
 * @copyright 2020 Aleksej Komarov
 * @license MIT
 */

import { Section, Stack, Tabs } from 'tgui-core/components';
import { ChatPageSettings } from '../chat/ChatPageSettings';
import { SETTINGS_TABS } from './constants';
import { ExportTab } from './SettingTabs/ExportTab';
import { TTSSettings } from './SettingTabs/TTSSettings';
import { useSettings } from './use-settings';

export const SettingsPanel = (props) => {
  const {
    settings: { view },
    updateSettings,
  } = useSettings();
  const { activeTab } = view;

  return (
    <Stack fill className="ChatSettings">
      <Stack.Item>
        <Section fitted fill minHeight="8em">
          <Tabs vertical>
            {SETTINGS_TABS.map((tab) => (
              <Tabs.Tab
                key={tab.id}
                selected={tab.id === activeTab}
                onClick={() =>
                  updateSettings({
                    view: {
                      ...view,
                      activeTab: tab.id,
                    },
                  })
                }
              >
                {tab.name}
              </Tabs.Tab>
            ))}
          </Tabs>
        </Section>
      </Stack.Item>
      <Stack.Item grow basis={0}>
        {activeTab === 'export' && <ExportTab />}
        {activeTab === 'chatPage' && <ChatPageSettings />}
        {activeTab === 'ttsSettings' && <TTSSettings />}
      </Stack.Item>
    </Stack>
  );
};
