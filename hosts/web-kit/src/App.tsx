import { AppShell, Burger, Group, NavLink, Title } from "@mantine/core";
import { useDisclosure } from "@mantine/hooks";
import { Link, Navigate, useLocation } from "react-router-dom";
import { appName, pages } from "./routes";
import { Surface } from "./Surface";

export function App() {
  const { pathname } = useLocation();
  const [opened, menu] = useDisclosure();
  if (pathname === "/" && !pages.includes("/")) return <Navigate to={pages[0]} replace />;
  return (
    <AppShell
      header={{ height: 56 }}
      navbar={{ width: 220, breakpoint: "sm", collapsed: { mobile: !opened } }}
      padding="md"
    >
      <AppShell.Header>
        <Group h="100%" px="md">
          <Burger
            opened={opened}
            onClick={menu.toggle}
            hiddenFrom="sm"
            size="sm"
            aria-label="Menu"
          />
          <Title order={4}>{appName}</Title>
        </Group>
      </AppShell.Header>
      <AppShell.Navbar p="xs">
        {pages.map((path) => (
          <NavLink
            key={path}
            component={Link}
            to={path}
            label={path === "/" ? "home" : path.slice(1).replaceAll("/", " · ")}
            active={path === pathname}
            onClick={menu.close}
            tt="capitalize"
          />
        ))}
      </AppShell.Navbar>
      <AppShell.Main>
        <Surface key={pathname} path={pathname} />
      </AppShell.Main>
    </AppShell>
  );
}
