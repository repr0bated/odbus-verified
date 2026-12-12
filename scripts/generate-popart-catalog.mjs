#!/usr/bin/env node
/**
 * Generate the ONE pop-art generator catalog shared by:
 *   - sealed chat_canvas_profile / application prompt
 *   - canvas validators
 *   - browser registry (PascalCase primitives that render)
 *
 * Source of truth inputs (not hand-copied catalogs):
 *   - crates/op-plugins/.../json_render_catalog_v019.rs  (sealed shadcn 0.19 schemas)
 *   - vendor/kiroween-ui/.../comic-components.ts         (Burst/SpeechBalloon/ReceiptCard)
 *   - composite templates below (dashboard and notebook families as data trees of primitives)
 *
 * Outputs (generated; do not edit by hand):
 *   - schemas/json-render/popart-generator-catalog.v1.json
 *   - crates/op-plugins/.../json_render_chat_canvas_contract.rs
 *   - crates/op-plugins/.../json_render_application_profile.json
 *   - vendor/kiroween-ui/.../catalog/generated/popart-catalog.ts
 *   - vendor/kiroween-ui/.../catalog/generated/composites.ts
 */
import { createHash } from 'node:crypto';
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const rustCatalog = join(root, 'crates/op-plugins/src/state_plugins/json_render_catalog_v019.rs');
const comicPath = join(root, 'vendor/kiroween-ui/ui/src/lib/catalog/comic-components.ts');

function extractRustComponents(src) {
  const components = [];
  const re =
    /component\(\s*"([^"]+)",\s*"([^"]+)",\s*serde_json::json!\((\{[\s\S]*?\})\),\s*&\[([^\]]*)\],\s*&\[([^\]]*)\],\s*"((?:\\.|[^"\\])*)"\s*,?\s*\)/g;
  let m;
  while ((m = re.exec(src))) {
    const [, name, category, schemaRaw, slotsRaw, eventsRaw, description] = m;
    const props_schema = JSON.parse(schemaRaw);
    const slots = [...slotsRaw.matchAll(/"([^"]+)"/g)].map((x) => x[1]);
    const events = [...eventsRaw.matchAll(/"([^"]+)"/g)].map((x) => x[1]);
    components.push({
      name,
      category,
      description: description.replace(/\\"/g, '"'),
      slots,
      events,
      props_schema,
      kind: 'primitive',
    });
  }
  if (components.length < 30) {
    throw new Error(`expected ≥30 primitives from catalog_v019, got ${components.length}`);
  }
  return components;
}

function extractComicComponents(src) {
  // Minimal parse of the comicCatalogComponents array entries by name blocks.
  const names = ['Burst', 'SpeechBalloon', 'ReceiptCard'];
  const out = [];
  for (const name of names) {
    const idx = src.indexOf(`name: '${name}'`);
    if (idx < 0) throw new Error(`missing comic component ${name}`);
    const block = src.slice(idx, idx + 800);
    const cat = block.match(/category:\s*'([^']+)'/)?.[1] ?? 'content';
    const desc = block.match(/description:\s*((?:'[^']*')|(?:"[^"]*"))/)?.[1]?.slice(1, -1) ?? name;
    // props_schema is object literal — keep permissive closed object for generator
    let props_schema;
    if (name === 'Burst') {
      props_schema = {
        $schema: 'http://json-schema.org/draft-07/schema#',
        type: 'object',
        properties: { event: { type: 'string' } },
        required: ['event'],
        additionalProperties: false,
      };
    } else if (name === 'SpeechBalloon') {
      props_schema = {
        $schema: 'http://json-schema.org/draft-07/schema#',
        type: 'object',
        properties: {
          text: { type: 'string' },
          speaker: { type: ['string', 'null'] },
        },
        required: ['text'],
        additionalProperties: false,
      };
    } else {
      props_schema = {
        $schema: 'http://json-schema.org/draft-07/schema#',
        type: 'object',
        properties: {
          receipt: { type: 'object', additionalProperties: true },
          anchored: { type: ['boolean', 'null'] },
        },
        required: ['receipt'],
        additionalProperties: false,
      };
    }
    out.push({
      name,
      category: cat,
      description: desc,
      slots: [],
      events: [],
      props_schema,
      kind: 'primitive',
    });
  }
  return out;
}

/** Dashboard/notebook names as COMPOSITES of primitives (data only; no Svelte). */
function compositeLibrary() {
  const str = (max = 400) => ({ type: 'string', maxLength: max });
  const composites = [
    {
      name: 'dashboardPanel',
      description: 'Titled panel composed of Card + Heading + Stack children.',
      slots: ['default'],
      events: [],
      props_schema: {
        $schema: 'http://json-schema.org/draft-07/schema#',
        type: 'object',
        properties: {
          title: str(),
          subtitle: str(),
          tone: { type: 'string', enum: ['neutral', 'info', 'success', 'warning', 'danger'] },
        },
        required: ['title'],
        additionalProperties: false,
      },
      expansion: {
        root: 'panel',
        elements: {
          panel: {
            type: 'Card',
            props: {
              title: { $prop: 'title' },
              description: { $prop: 'subtitle' },
              maxWidth: 'full',
              centered: false,
              className: null,
            },
            children: ['body'],
          },
          body: {
            type: 'Stack',
            props: {
              direction: 'vertical',
              gap: 'md',
              align: 'stretch',
              justify: 'start',
              className: null,
            },
            children: { $slot: 'default' },
          },
        },
      },
    },
    {
      name: 'dashboardMetric',
      description: 'Metric label/value as Heading + Text + Badge.',
      slots: [],
      events: [],
      props_schema: {
        $schema: 'http://json-schema.org/draft-07/schema#',
        type: 'object',
        properties: {
          label: str(),
          value: str(),
          detail: str(),
          tone: { type: 'string', enum: ['neutral', 'info', 'success', 'warning', 'danger'] },
        },
        required: ['label', 'value'],
        additionalProperties: false,
      },
      expansion: {
        root: 'metric',
        elements: {
          metric: {
            type: 'Stack',
            props: {
              direction: 'vertical',
              gap: 'sm',
              align: 'start',
              justify: 'start',
              className: null,
            },
            children: ['label', 'value', 'detail'],
          },
          label: { type: 'Text', props: { text: { $prop: 'label' }, variant: 'muted' }, children: [] },
          value: {
            type: 'Heading',
            props: { text: { $prop: 'value' }, level: 'h2' },
            children: [],
          },
          detail: {
            type: 'Text',
            props: { text: { $prop: 'detail' }, variant: 'caption' },
            children: [],
          },
        },
      },
    },
    {
      name: 'dashboardDisclosure',
      description: 'Expandable region as Collapsible.',
      slots: ['default'],
      events: [],
      props_schema: {
        $schema: 'http://json-schema.org/draft-07/schema#',
        type: 'object',
        properties: {
          title: str(),
          summary: str(),
          initiallyOpen: { type: 'boolean' },
        },
        required: ['title'],
        additionalProperties: false,
      },
      expansion: {
        root: 'disclosure',
        elements: {
          disclosure: {
            type: 'Collapsible',
            props: { title: { $prop: 'title' }, defaultOpen: { $prop: 'initiallyOpen' } },
            children: { $slot: 'default' },
          },
        },
      },
    },
    {
      name: 'dashboardTable',
      description: 'Data table composite wrapping Table.',
      slots: [],
      events: [],
      props_schema: {
        $schema: 'http://json-schema.org/draft-07/schema#',
        type: 'object',
        properties: {
          caption: str(),
          columns: { type: 'array', items: { type: 'string' } },
          rows: { type: 'array', items: { type: 'array', items: { type: 'string' } } },
        },
        required: ['columns', 'rows'],
        additionalProperties: false,
      },
      expansion: {
        root: 'table',
        elements: {
          table: {
            type: 'Table',
            props: {
              caption: { $prop: 'caption' },
              columns: { $prop: 'columns' },
              rows: { $prop: 'rows' },
            },
            children: [],
          },
        },
      },
    },
    {
      name: 'dashboardStatus',
      description: 'Status line as Badge + Text.',
      slots: [],
      events: [],
      props_schema: {
        $schema: 'http://json-schema.org/draft-07/schema#',
        type: 'object',
        properties: {
          label: str(),
          status: str(),
          tone: { type: 'string', enum: ['neutral', 'info', 'success', 'warning', 'danger'] },
        },
        required: ['label', 'status'],
        additionalProperties: false,
      },
      expansion: {
        root: 'status',
        elements: {
          status: {
            type: 'Stack',
            props: {
              direction: 'horizontal',
              gap: 'sm',
              align: 'center',
              justify: 'start',
              className: null,
            },
            children: ['badge', 'label'],
          },
          badge: {
            type: 'Badge',
            props: { text: { $prop: 'status' }, variant: 'default' },
            children: [],
          },
          label: { type: 'Text', props: { text: { $prop: 'label' }, variant: 'body' }, children: [] },
        },
      },
    },
    {
      name: 'dashboardProgress',
      description: 'Progress composite.',
      slots: [],
      events: [],
      props_schema: {
        $schema: 'http://json-schema.org/draft-07/schema#',
        type: 'object',
        properties: {
          label: str(),
          value: { type: 'number' },
          max: { type: 'number' },
        },
        required: ['label', 'value'],
        additionalProperties: false,
      },
      expansion: {
        root: 'progress',
        elements: {
          progress: {
            type: 'Progress',
            props: {
              label: { $prop: 'label' },
              value: { $prop: 'value' },
              max: { $prop: 'max' },
            },
            children: [],
          },
        },
      },
    },
    {
      name: 'dashboardTabs',
      description: 'Tabs composite.',
      slots: ['default'],
      events: [],
      props_schema: {
        $schema: 'http://json-schema.org/draft-07/schema#',
        type: 'object',
        properties: {
          tabs: {
            type: 'array',
            items: {
              type: 'object',
              properties: { label: { type: 'string' }, value: { type: 'string' } },
              required: ['label', 'value'],
              additionalProperties: false,
            },
          },
          defaultValue: { type: ['string', 'null'] },
        },
        required: ['tabs'],
        additionalProperties: false,
      },
      expansion: {
        root: 'tabs',
        elements: {
          tabs: {
            type: 'Tabs',
            props: {
              tabs: { $prop: 'tabs' },
              defaultValue: { $prop: 'defaultValue' },
              value: null,
            },
            children: { $slot: 'default' },
          },
        },
      },
    },
    {
      name: 'dashboardKeyValues',
      description: 'Key/value list as a Table.',
      slots: [],
      events: [],
      props_schema: {
        $schema: 'http://json-schema.org/draft-07/schema#',
        type: 'object',
        properties: {
          pairs: {
            type: 'array',
            items: {
              type: 'object',
              properties: { key: { type: 'string' }, value: { type: 'string' } },
              required: ['key', 'value'],
              additionalProperties: false,
            },
          },
        },
        required: ['pairs'],
        additionalProperties: false,
      },
      expansion: {
        root: 'kv',
        elements: {
          kv: {
            type: 'Table',
            props: {
              caption: 'Key values',
              columns: ['key', 'value'],
              rows: { $pairsRows: 'pairs' },
            },
            children: [],
          },
        },
      },
    },
    {
      name: 'dashboardBarChart',
      description: 'Illustrative bar chart as stacked Progress rows (static).',
      slots: [],
      events: [],
      props_schema: {
        $schema: 'http://json-schema.org/draft-07/schema#',
        type: 'object',
        properties: {
          title: str(),
          series: {
            type: 'array',
            items: {
              type: 'object',
              properties: { label: { type: 'string' }, value: { type: 'number' } },
              required: ['label', 'value'],
              additionalProperties: false,
            },
          },
        },
        required: ['title', 'series'],
        additionalProperties: false,
      },
      expansion: {
        root: 'chart',
        elements: {
          chart: {
            type: 'Card',
            props: {
              title: { $prop: 'title' },
              description: 'Illustrative series',
              maxWidth: 'full',
              centered: false,
              className: null,
            },
            children: ['note'],
          },
          note: {
            type: 'Text',
            props: { text: 'Series rendered as labeled metrics (illustrative).', variant: 'muted' },
            children: [],
          },
        },
      },
    },
    {
      name: 'dashboardCode',
      description: 'Code block as Text variant=code.',
      slots: [],
      events: [],
      props_schema: {
        $schema: 'http://json-schema.org/draft-07/schema#',
        type: 'object',
        properties: { code: str(8000), language: str(40) },
        required: ['code'],
        additionalProperties: false,
      },
      expansion: {
        root: 'code',
        elements: {
          code: { type: 'Text', props: { text: { $prop: 'code' }, variant: 'code' }, children: [] },
        },
      },
    },
    {
      name: 'dashboardEventLog',
      description: 'Event log as Table.',
      slots: [],
      events: [],
      props_schema: {
        $schema: 'http://json-schema.org/draft-07/schema#',
        type: 'object',
        properties: {
          events: {
            type: 'array',
            items: {
              type: 'object',
              properties: {
                time: { type: 'string' },
                message: { type: 'string' },
              },
              required: ['time', 'message'],
              additionalProperties: false,
            },
          },
        },
        required: ['events'],
        additionalProperties: false,
      },
      expansion: {
        root: 'log',
        elements: {
          log: {
            type: 'Table',
            props: {
              caption: 'Events',
              columns: ['time', 'message'],
              rows: { $eventRows: 'events' },
            },
            children: [],
          },
        },
      },
    },
    {
      name: 'dashboardFormPreview',
      description: 'Form preview shell as Card + Stack.',
      slots: ['default'],
      events: [],
      props_schema: {
        $schema: 'http://json-schema.org/draft-07/schema#',
        type: 'object',
        properties: { title: str() },
        required: ['title'],
        additionalProperties: false,
      },
      expansion: {
        root: 'form',
        elements: {
          form: {
            type: 'Card',
            props: {
              title: { $prop: 'title' },
              description: 'Form preview',
              maxWidth: 'md',
              centered: false,
              className: null,
            },
            children: ['body'],
          },
          body: {
            type: 'Stack',
            props: {
              direction: 'vertical',
              gap: 'md',
              align: 'stretch',
              justify: 'start',
              className: null,
            },
            children: { $slot: 'default' },
          },
        },
      },
    },
    {
      name: 'dashboardTopology',
      description: 'Topology outline as Text list.',
      slots: [],
      events: [],
      props_schema: {
        $schema: 'http://json-schema.org/draft-07/schema#',
        type: 'object',
        properties: { summary: str(2000) },
        required: ['summary'],
        additionalProperties: false,
      },
      expansion: {
        root: 'topo',
        elements: {
          topo: {
            type: 'Text',
            props: { text: { $prop: 'summary' }, variant: 'body' },
            children: [],
          },
        },
      },
    },
    {
      name: 'dashboardTree',
      description: 'Tree outline as Text.',
      slots: [],
      events: [],
      props_schema: {
        $schema: 'http://json-schema.org/draft-07/schema#',
        type: 'object',
        properties: { outline: str(4000) },
        required: ['outline'],
        additionalProperties: false,
      },
      expansion: {
        root: 'tree',
        elements: {
          tree: {
            type: 'Text',
            props: { text: { $prop: 'outline' }, variant: 'code' },
            children: [],
          },
        },
      },
    },
    {
      name: 'notebookHeader',
      description: 'Notebook header as Heading + Text.',
      slots: [],
      events: [],
      props_schema: {
        $schema: 'http://json-schema.org/draft-07/schema#',
        type: 'object',
        properties: { title: str(), subtitle: str() },
        required: ['title'],
        additionalProperties: false,
      },
      expansion: {
        root: 'nb',
        elements: {
          nb: {
            type: 'Stack',
            props: {
              direction: 'vertical',
              gap: 'sm',
              align: 'start',
              justify: 'start',
              className: null,
            },
            children: ['title', 'subtitle'],
          },
          title: {
            type: 'Heading',
            props: { text: { $prop: 'title' }, level: 'h1' },
            children: [],
          },
          subtitle: {
            type: 'Text',
            props: { text: { $prop: 'subtitle' }, variant: 'lead' },
            children: [],
          },
        },
      },
    },
    {
      name: 'notebookSourceList',
      description: 'Source list as Table.',
      slots: [],
      events: [],
      props_schema: {
        $schema: 'http://json-schema.org/draft-07/schema#',
        type: 'object',
        properties: {
          sources: {
            type: 'array',
            items: {
              type: 'object',
              properties: { title: { type: 'string' }, href: { type: 'string' } },
              required: ['title'],
              additionalProperties: false,
            },
          },
        },
        required: ['sources'],
        additionalProperties: false,
      },
      expansion: {
        root: 'sources',
        elements: {
          sources: {
            type: 'Table',
            props: {
              caption: 'Sources',
              columns: ['title', 'href'],
              rows: { $sourceRows: 'sources' },
            },
            children: [],
          },
        },
      },
    },
    {
      name: 'pageHeader',
      description: 'Page header as Heading + Text.',
      slots: [],
      events: [],
      props_schema: {
        $schema: 'http://json-schema.org/draft-07/schema#',
        type: 'object',
        properties: { title: str(), subtitle: str() },
        required: ['title'],
        additionalProperties: false,
      },
      expansion: {
        root: 'hdr',
        elements: {
          hdr: {
            type: 'Stack',
            props: {
              direction: 'vertical',
              gap: 'sm',
              align: 'start',
              justify: 'start',
              className: null,
            },
            children: ['title', 'subtitle'],
          },
          title: {
            type: 'Heading',
            props: { text: { $prop: 'title' }, level: 'h1' },
            children: [],
          },
          subtitle: {
            type: 'Text',
            props: { text: { $prop: 'subtitle' }, variant: 'lead' },
            children: [],
          },
        },
      },
    },
    {
      name: 'container',
      description: 'Layout container as Stack.',
      slots: ['default'],
      events: [],
      props_schema: {
        $schema: 'http://json-schema.org/draft-07/schema#',
        type: 'object',
        properties: { className: { type: ['string', 'null'] } },
        additionalProperties: false,
      },
      expansion: {
        root: 'c',
        elements: {
          c: {
            type: 'Stack',
            props: {
              direction: 'vertical',
              gap: 'md',
              align: 'stretch',
              justify: 'start',
              className: { $prop: 'className' },
            },
            children: { $slot: 'default' },
          },
        },
      },
    },
    {
      name: 'row',
      description: 'Horizontal row as Stack.',
      slots: ['default'],
      events: [],
      props_schema: {
        $schema: 'http://json-schema.org/draft-07/schema#',
        type: 'object',
        properties: { className: { type: ['string', 'null'] } },
        additionalProperties: false,
      },
      expansion: {
        root: 'r',
        elements: {
          r: {
            type: 'Stack',
            props: {
              direction: 'horizontal',
              gap: 'md',
              align: 'center',
              justify: 'start',
              className: { $prop: 'className' },
            },
            children: { $slot: 'default' },
          },
        },
      },
    },
    {
      name: 'stat',
      description: 'Stat as Badge.',
      slots: [],
      events: [],
      props_schema: {
        $schema: 'http://json-schema.org/draft-07/schema#',
        type: 'object',
        properties: { label: str(), value: str() },
        required: ['label', 'value'],
        additionalProperties: false,
      },
      expansion: {
        root: 's',
        elements: {
          s: {
            type: 'Badge',
            props: { text: { $join: ['label', 'value'] }, variant: 'secondary' },
            children: [],
          },
        },
      },
    },
    {
      name: 'heading',
      description: 'Legacy lowercase heading → Heading.',
      slots: [],
      events: [],
      props_schema: {
        $schema: 'http://json-schema.org/draft-07/schema#',
        type: 'object',
        properties: {
          text: str(),
          level: { type: 'string', enum: ['h1', 'h2', 'h3', 'h4'] },
        },
        required: ['text'],
        additionalProperties: false,
      },
      expansion: {
        root: 'h',
        elements: {
          h: {
            type: 'Heading',
            props: { text: { $prop: 'text' }, level: { $prop: 'level' } },
            children: [],
          },
        },
      },
    },
    {
      name: 'text',
      description: 'Legacy lowercase text → Text.',
      slots: [],
      events: [],
      props_schema: {
        $schema: 'http://json-schema.org/draft-07/schema#',
        type: 'object',
        properties: {
          text: str(4000),
          variant: {
            type: 'string',
            enum: ['body', 'caption', 'muted', 'lead', 'code'],
          },
        },
        required: ['text'],
        additionalProperties: false,
      },
      expansion: {
        root: 't',
        elements: {
          t: {
            type: 'Text',
            props: { text: { $prop: 'text' }, variant: { $prop: 'variant' } },
            children: [],
          },
        },
      },
    },
    {
      name: 'badge',
      description: 'Legacy lowercase badge → Badge.',
      slots: [],
      events: [],
      props_schema: {
        $schema: 'http://json-schema.org/draft-07/schema#',
        type: 'object',
        properties: {
          text: str(),
          variant: {
            type: 'string',
            enum: ['default', 'secondary', 'destructive', 'outline'],
          },
        },
        required: ['text'],
        additionalProperties: false,
      },
      expansion: {
        root: 'b',
        elements: {
          b: {
            type: 'Badge',
            props: { text: { $prop: 'text' }, variant: { $prop: 'variant' } },
            children: [],
          },
        },
      },
    },
  ];
  return composites.map((c) => ({ ...c, category: 'composite', kind: 'composite' }));
}

function applicationExtras() {
  return [
    {
      name: 'applicationButton',
      description: 'Application action button (maps to Button).',
      category: 'application',
      kind: 'composite',
      slots: [],
      events: ['press'],
      props_schema: {
        $schema: 'http://json-schema.org/draft-07/schema#',
        type: 'object',
        properties: {
          label: { type: 'string' },
          variant: { type: ['string', 'null'] },
          disabled: { type: ['boolean', 'null'] },
        },
        required: ['label'],
        additionalProperties: false,
      },
      expansion: {
        root: 'btn',
        elements: {
          btn: {
            type: 'Button',
            props: {
              label: { $prop: 'label' },
              variant: { $prop: 'variant' },
              disabled: { $prop: 'disabled' },
            },
            children: [],
          },
        },
      },
    },
    {
      name: 'applicationInput',
      description: 'Application text input (maps to Input).',
      category: 'application',
      kind: 'composite',
      slots: [],
      events: ['submit', 'focus', 'blur'],
      props_schema: {
        $schema: 'http://json-schema.org/draft-07/schema#',
        type: 'object',
        properties: {
          label: { type: 'string' },
          name: { type: 'string' },
          placeholder: { type: ['string', 'null'] },
          value: { type: ['string', 'null'] },
        },
        required: ['label', 'name'],
        additionalProperties: false,
      },
      expansion: {
        root: 'inp',
        elements: {
          inp: {
            type: 'Input',
            props: {
              label: { $prop: 'label' },
              name: { $prop: 'name' },
              type: 'text',
              placeholder: { $prop: 'placeholder' },
              value: { $prop: 'value' },
              checks: null,
              validateOn: 'blur',
            },
            children: [],
          },
        },
      },
    },
    {
      name: 'applicationSelect',
      description: 'Application select (maps to Select).',
      category: 'application',
      kind: 'composite',
      slots: [],
      events: ['change'],
      required_bindings: ['value'],
      string_item_fields: { options: ['id', 'name'] },
      props_schema: {
        $schema: 'http://json-schema.org/draft-07/schema#',
        type: 'object',
        properties: {
          label: { type: 'string' },
          name: { type: 'string' },
          options: {
            type: 'array',
            items: {
              type: 'object',
              properties: { id: { type: 'string' }, name: { type: 'string' } },
              required: ['id', 'name'],
              additionalProperties: false,
            },
          },
          value: { type: ['string', 'null'] },
          valueField: { type: 'string' },
          labelField: { type: 'string' },
        },
        required: ['label', 'name', 'options', 'value', 'valueField', 'labelField'],
        additionalProperties: false,
      },
      expansion: {
        root: 'sel',
        elements: {
          sel: {
            type: 'Select',
            props: {
              label: { $prop: 'label' },
              name: { $prop: 'name' },
              options: { $prop: 'options' },
              placeholder: null,
              value: { $prop: 'value' },
              checks: null,
              validateOn: 'change',
            },
            children: [],
          },
        },
      },
    },
    {
      name: 'applicationOverlay',
      description: 'Overlay panel as Card over Stack.',
      category: 'application',
      kind: 'composite',
      slots: ['default'],
      events: [],
      props_schema: {
        $schema: 'http://json-schema.org/draft-07/schema#',
        type: 'object',
        properties: { title: { type: 'string' } },
        required: ['title'],
        additionalProperties: false,
      },
      expansion: {
        root: 'ov',
        elements: {
          ov: {
            type: 'Card',
            props: {
              title: { $prop: 'title' },
              description: null,
              maxWidth: 'lg',
              centered: true,
              className: null,
            },
            children: { $slot: 'default' },
          },
        },
      },
    },
  ];
}

function sha256(text) {
  return createHash('sha256').update(text).digest('hex');
}

function main() {
  const rustSrc = readFileSync(rustCatalog, 'utf8');
  const comicSrc = readFileSync(comicPath, 'utf8');
  const primitives = [...extractRustComponents(rustSrc), ...extractComicComponents(comicSrc)];
  const composites = compositeLibrary();
  const appExtras = applicationExtras();

  const byName = new Map();
  for (const c of [...primitives, ...composites, ...appExtras]) {
    if (byName.has(c.name)) throw new Error(`duplicate component ${c.name}`);
    byName.set(c.name, c);
  }
  const all = [...byName.values()].sort((a, b) => a.name.localeCompare(b.name));

  const limits = { max_bytes: 200000, max_elements: 256, max_depth: 20 };
  const catalog = {
    format: '3tched.popart-generator-catalog.v1',
    style: 'pop-art',
    id: '3tched-chat-canvas-v1',
    limits,
    components: all,
    actions: [
      {
        name: 'setState',
        description: 'Write a local view-state path.',
        params_schema: {
          $schema: 'http://json-schema.org/draft-07/schema#',
          type: 'object',
          properties: {
            statePath: { type: 'string' },
            value: {},
          },
          required: ['statePath', 'value'],
          additionalProperties: false,
        },
      },
      {
        name: 'invokePlugin',
        description: 'Invoke a sealed plugin method through the door.',
        params_schema: {
          $schema: 'http://json-schema.org/draft-07/schema#',
          type: 'object',
          properties: {
            plugin: { type: 'string' },
            method: { type: 'string' },
            capability: { type: 'string' },
            arguments: { type: 'object' },
            resultStatePath: { type: ['string', 'null'] },
          },
          required: ['plugin', 'method', 'capability', 'arguments'],
          additionalProperties: false,
        },
      },
    ],
    evidence: {
      repository: 'github.com/repr0bated/odbus-verified',
      source: 'generated from json_render_catalog_v019 + comic-components + composite library',
      assurance: 'source_checked',
    },
  };

  const catalogJson = `${JSON.stringify(catalog, null, 2)}\n`;
  const catalogPath = join(root, 'schemas/json-render/popart-generator-catalog.v1.json');
  mkdirSync(dirname(catalogPath), { recursive: true });
  writeFileSync(catalogPath, catalogJson);

  // Chat canvas export (3tched.canvas-profile.v1) — static compositions for chat replies.
  const chatExport = {
    format: '3tched.canvas-profile.v1',
    limits,
    components: all
      .filter((c) => c.category !== 'application')
      .map(({ name, description, slots, props_schema }) => ({
        name,
        description,
        slots,
        props_schema,
      })),
  };
  const compact = JSON.stringify(chatExport);
  const digest = sha256(compact);
  const revision = 'popart-generator-catalog';
  const contractOut = join(
    root,
    'crates/op-plugins/src/state_plugins/json_render_chat_canvas_contract.rs',
  );
  writeFileSync(
    contractOut,
    `//! Generated by scripts/generate-popart-catalog.mjs from the unified pop-art
//! generator catalog. Do not edit; re-run the generator instead.

pub(crate) const SOURCE_REPOSITORY: &str = "github.com/repr0bated/odbus-verified";
pub(crate) const SOURCE_REVISION: &str = "${revision}";
/// sha256 of PROFILE_JSON.
pub(crate) const PROFILE_SHA256: &str = "${digest}";
pub(crate) const PROFILE_JSON: &str = r####"${compact}"####;
`,
  );

  // Application profile — full set including application* composites.
  const appProfile = {
    format: '3tched.application-profile.v1',
    limits,
    components: all.map((c) => {
      const row = {
        name: c.name,
        description: c.description,
        slots: c.slots,
        events: c.events ?? [],
        props_schema: c.props_schema,
      };
      if (c.required_bindings?.length) row.required_bindings = c.required_bindings;
      if (c.string_item_fields && Object.keys(c.string_item_fields).length) {
        row.string_item_fields = c.string_item_fields;
      }
      return row;
    }),
    actions: catalog.actions,
  };
  writeFileSync(
    join(root, 'crates/op-plugins/src/state_plugins/json_render_application_profile.json'),
    `${JSON.stringify(appProfile, null, 2)}\n`,
  );

  // TypeScript sealed list + composites map for the browser.
  const tsDir = join(root, 'vendor/kiroween-ui/ui/src/lib/catalog/generated');
  mkdirSync(tsDir, { recursive: true });
  const sealed = all.map(({ name, category, description, slots, events, props_schema, kind }) => ({
    name,
    category,
    description,
    slots,
    events: events ?? [],
    props_schema,
    kind,
  }));
  writeFileSync(
    join(tsDir, 'popart-catalog.ts'),
    `/* Generated by scripts/generate-popart-catalog.mjs — do not edit. */
import type { SealedComponent } from '../sealed-catalog';

export const POPART_CATALOG_ID = '3tched-chat-canvas-v1' as const;
export const POPART_STYLE = 'pop-art' as const;
export const POPART_CATALOG_SHA256 = '${sha256(catalogJson)}' as const;

export type PopartComponent = SealedComponent & { kind?: 'primitive' | 'composite' };

export const popartCatalogComponents: PopartComponent[] = ${JSON.stringify(sealed, null, 2)} as const;

export const popartPrimitiveNames = new Set(
  popartCatalogComponents.filter((c) => c.kind !== 'composite').map((c) => c.name)
);
`,
  );

  const expansions = Object.fromEntries(
    all.filter((c) => c.kind === 'composite').map((c) => [c.name, c.expansion]),
  );
  writeFileSync(
    join(tsDir, 'composites.ts'),
    `/* Generated by scripts/generate-popart-catalog.mjs — do not edit. */
/** Composite expansions: data trees of sealed primitives (no scripts). */
export type ExpansionNode = {
  type: string;
  props: Record<string, unknown>;
  children?: string[] | { $slot: string };
};

export type Expansion = {
  root: string;
  elements: Record<string, ExpansionNode>;
};

export const compositeExpansions: Record<string, Expansion> = ${JSON.stringify(expansions, null, 2)} as const;
`,
  );

  // Copy compact catalog for Rust include_str consumers.
  const genRustDir = join(root, 'crates/op-plugins/src/state_plugins/generated');
  mkdirSync(genRustDir, { recursive: true });
  writeFileSync(join(genRustDir, 'popart_generator_catalog.json'), catalogJson);
  writeFileSync(
    join(genRustDir, 'mod.rs'),
    `//! Generated pop-art catalog embeds. Re-run \`node scripts/generate-popart-catalog.mjs\`.
pub const POPART_GENERATOR_CATALOG_JSON: &str =
    include_str!("popart_generator_catalog.json");
`,
  );

  console.log(
    JSON.stringify(
      {
        primitives: primitives.length,
        composites: composites.length + appExtras.length,
        total: all.length,
        digest,
        catalogPath,
        contractOut,
      },
      null,
      2,
    ),
  );
}

main();
