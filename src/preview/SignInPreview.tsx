import { LinkDevicePage, SignInScreen } from "../components/DeviceSignIn.tsx";
import { SetupLink } from "../components/InviteUserDialog.tsx";
import { Dialog, DialogContent } from "../components/ui/dialog.tsx";
import { previewUser } from "./fixtures.ts";
import { PREVIEW_DEVICE_CODE } from "./signInFixtures.ts";

const reset = { username: "mika", setupToken: "example-only-not-a-real-reset-1", reset: true };
const invite = { username: "ren", setupToken: "example-only-not-a-real-invite-1" };

function closePreview(): void {}

export function SignInPreview({ state }: { readonly state: string }): React.JSX.Element {
  if (state === "login-reset") {
    return <SignInScreen invite={reset} />;
  }
  if (state === "admin-users-link" || state === "admin-users-reset-link") {
    return (
      <Dialog open>
        <DialogContent className="sm:max-w-md">
          <SetupLink invite={state === "admin-users-link" ? invite : reset} origin="https://nanime.example.test" onDone={closePreview} />
        </DialogContent>
      </Dialog>
    );
  }
  if (state.startsWith("login-setup")) {
    return <SignInScreen invite={invite} user={state === "login-setup-signed-in" ? previewUser : null} />;
  }
  if (state === "login-tv") {
    return <SignInScreen tv />;
  }
  return <LinkDevicePage code={state === "link" ? PREVIEW_DEVICE_CODE : ""} user={previewUser} />;
}
