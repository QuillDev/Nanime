import { Suspense } from "react";
import { useCurrentUser } from "./hooks/useAuth.ts";
import {
  navigateToShows,
  useMediaRoute,
  type MediaRoute,
} from "./hooks/useMediaRoute.ts";
import type { AuthUser } from "./types.ts";
import { AdminAppRoute, LinkDevicePageRoute, MediaAppRoute, ProfileAppRoute, SignInScreenRoute } from "./routeModules.ts";
import { PageSkeleton } from "./components/PageSkeleton.tsx";
import { skeletonPage } from "./lib/skeletonPage.ts";
import { SessionProviders } from "./components/SessionProviders.tsx";

const AdminApp = AdminAppRoute.Component;
const MediaApp = MediaAppRoute.Component;
const ProfileApp = ProfileAppRoute.Component;
const SignInScreen = SignInScreenRoute.Component;
const LinkDevicePage = LinkDevicePageRoute.Component;
const SIGN_IN_LOADING = <div className="min-h-screen bg-background" />;
// Placeholders shaped like the page the URL opens, shown before the session check and page code finish.
const PAGE_LOADING = {
  home: <PageSkeleton page="home" />,
  show: <PageSkeleton page="show" />,
  results: <PageSkeleton page="results" />,
  profile: <PageSkeleton page="profile" />,
  admin: <PageSkeleton page="admin" />,
} as const;

function AdminForbidden(): React.JSX.Element {
  return (
    <main className="flex min-h-screen flex-col items-center justify-center gap-4 bg-background px-6 text-center">
      <h1 className="text-2xl font-bold">Administrator access required</h1>
      <p className="text-sm text-muted-foreground">This dashboard is not available to your account.</p>
      <button
        type="button"
        onClick={navigateToShows}
        className="rounded-md bg-primary px-4 py-2 text-sm font-semibold text-primary-foreground"
      >
        Return to library
      </button>
    </main>
  );
}

export function App(): React.JSX.Element {
  const currentUser = useCurrentUser();
  const route = useMediaRoute();
  const loading = PAGE_LOADING[skeletonPage(route)];
  if (currentUser.status === "pending") {
    return loading;
  }
  if (currentUser.status === "error") {
    return (
      <main className="flex min-h-screen items-center justify-center bg-background text-destructive">
        Failed to check session: {currentUser.error.message}
      </main>
    );
  }
  if (currentUser.data === null || route.invite !== null) {
    return (
      <Suspense fallback={SIGN_IN_LOADING}>
        <SignInScreen invite={route.invite} user={currentUser.data} />
      </Suspense>
    );
  }
  return (
    <Suspense fallback={loading}>
      <SessionProviders key={currentUser.data.id} userId={currentUser.data.id}>
        {authenticatedView(currentUser.data, route)}
      </SessionProviders>
    </Suspense>
  );
}

function authenticatedView(user: AuthUser, route: MediaRoute): React.JSX.Element {
  if (route.deviceCode !== null) {
    return <LinkDevicePage code={route.deviceCode.toUpperCase()} user={user} />;
  }
  if (route.admin) {
    return user.isAdmin
      ? <AdminApp user={user} tab={route.adminTab} />
      : <AdminForbidden />;
  }
  return route.profile ? <ProfileApp user={user} /> : <MediaApp user={user} />;
}
