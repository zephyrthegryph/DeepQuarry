import { useEffect, useState } from 'react';
import { Button, Section } from 'tgui-core/components';
import { type MenuItem, menuSections, run } from './menu';

function Items({ items }: { items: MenuItem[] }) {
  return (
    <div className="menu-row">
      {items.map((item) => (
        <Button
          icon={item.icon}
          key={item.command}
          onClick={() => run(item.command)}
        >
          {item.label}
        </Button>
      ))}
    </div>
  );
}

/** winget answers by property, or by element.property on some client builds. */
function prop(props: Record<string, any>, name: string) {
  return `${props?.[name] ?? props?.[`map.${name}`] ?? props?.[`mapwindow.map.${name}`] ?? ''}`;
}

export function MenuPage({
  menuCommands,
  children,
}: {
  menuCommands: string[];
  children: React.ReactNode;
}) {
  const [fullscreen, setFullscreen] = useState(false);

  useEffect(() => {
    Byond.winget('mainwindow', ['is-fullscreen']).then(
      (props: Record<string, any>) => {
        setFullscreen(prop(props, 'is-fullscreen') === 'true');
      },
    );
  }, []);

  // The server owns the choice (a saved preference, borderless fullscreen by default).
  function toggleFullscreen() {
    setFullscreen(!fullscreen);
    run('toggle-fullscreen');
  }

  return (
    <>
      <Section title="Game">
        <Items items={menuSections(menuCommands)[0].items} />
        <div className="menu-row">
          <Button selected={fullscreen} onClick={toggleFullscreen}>
            Fullscreen (no title bar)
          </Button>
        </div>
        {children}
      </Section>
      <Section title="Round">
        <Items items={menuSections(menuCommands)[1].items} />
      </Section>
    </>
  );
}
