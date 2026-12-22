import { useBackend } from 'tgui/backend';
import { Label } from 'tgui/components/Label';
import { Button, Stack } from 'tgui-core/components';

type InputButtonsData = {
  large_buttons: boolean;
  swapped_buttons: boolean;
};

type InputButtonsProps = {
  input: string | number | string[] | [string, number][];
} & Partial<{
  on_submit: () => void;
  on_cancel: () => void;
  message: string;
  /** Disables the submit button */
  disabled: boolean;
}>;

export const InputButtons = (props: InputButtonsProps) => {
  const { act, data } = useBackend<InputButtonsData>();
  const { large_buttons, swapped_buttons } = data;
  const { input, message, on_submit, on_cancel, disabled } = props;

  let on_submit_actual = on_submit;
  if (!on_submit_actual) {
    on_submit_actual = () => {
      act('submit', { entry: input });
    };
  }

  let on_cancel_actual = on_cancel;
  if (!on_cancel_actual) {
    on_cancel_actual = () => {
      act('cancel');
    };
  }

  const submitButton = (
    <Button
      color="good"
      disabled={disabled}
      fluid={!!large_buttons}
      height={!!large_buttons && 2}
      onClick={on_submit_actual}
      style={{
        display: 'flex',
        justifyContent: 'center',
        alignItems: 'center',
        margin: 0,
        padding: 0,
      }}
      textAlign="center"
      tooltip={large_buttons && message}
      width={!large_buttons && 6}
    >
      {large_buttons ? 'SUBMIT' : 'Submit'}
    </Button>
  );
  const cancelButton = (
    <Button
      color="bad"
      fluid={!!large_buttons}
      height={!!large_buttons && 2}
      onClick={on_cancel_actual}
      style={{
        display: 'flex',
        justifyContent: 'center',
        alignItems: 'center',
        margin: 0,
        padding: 0,
      }}
      textAlign="center"
      width={!large_buttons && 6}
    >
      {large_buttons ? 'CANCEL' : 'Cancel'}
    </Button>
  );

  return (
    <Stack
      align="center"
      direction={!swapped_buttons ? 'row' : 'row-reverse'}
      style={{ width: '100%' }}
      justify="space-between"
    >
      {large_buttons ? (
        <Stack.Item grow basis={0}>
          {cancelButton}
        </Stack.Item>
      ) : (
        <Stack.Item>{cancelButton}</Stack.Item>
      )}
      {!large_buttons && message && (
        <Stack.Item>
          <Label textAlign="center">{message}</Label>
        </Stack.Item>
      )}
      {large_buttons ? (
        <Stack.Item grow basis={0}>
          {submitButton}
        </Stack.Item>
      ) : (
        <Stack.Item>{submitButton}</Stack.Item>
      )}
    </Stack>
  );
};
