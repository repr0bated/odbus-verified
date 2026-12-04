/**
 * Stub generator-mode canvas for local demo / screenshots (no live bridge).
 * Uses sealed pop-art primitives + one composite + one pending-review entry.
 */
import type { Spec } from '@json-render/svelte';
import type { PendingComposite } from '../catalog/expand-composites';
import { registerPending } from '../catalog/pending-store';
import { popartCatalogComponents } from '../catalog/generated/popart-catalog';
import type { SealedComponent } from '../catalog/sealed-catalog';

export const stubPendingComposite: PendingComposite = {
  name: 'metricStrip',
  description: 'Horizontal strip of three illustrative metrics (pending-review).',
  review_flag: 'pending-review',
  props_schema: {
    type: 'object',
    properties: {
      a: { type: 'string' },
      b: { type: 'string' },
      c: { type: 'string' }
    },
    required: ['a', 'b', 'c'],
    additionalProperties: false
  },
  expansion: {
    root: 'strip',
    elements: {
      strip: {
        type: 'Stack',
        props: {
          direction: 'horizontal',
          gap: 'md',
          align: 'stretch',
          justify: 'between',
          className: null
        },
        children: ['m1', 'm2', 'm3']
      },
      m1: {
        type: 'Badge',
        props: { text: { $prop: 'a' }, variant: 'default' },
        children: []
      },
      m2: {
        type: 'Badge',
        props: { text: { $prop: 'b' }, variant: 'secondary' },
        children: []
      },
      m3: {
        type: 'Badge',
        props: { text: { $prop: 'c' }, variant: 'outline' },
        children: []
      }
    }
  }
};

/** Sample ui_render / application-mode canvas a stub model would return. */
export const stubGeneratedSpec: Spec = {
  root: 'page',
  elements: {
    page: {
      type: 'Stack',
      props: {
        direction: 'vertical',
        gap: 'lg',
        align: 'stretch',
        justify: 'start',
        className: null
      },
      children: ['header', 'panel', 'strip', 'table', 'note']
    },
    header: {
      type: 'pageHeader',
      props: {
        title: 'Pop-art generator view',
        subtitle: 'Stub ui_render turn — illustrative data only'
      },
      children: []
    },
    panel: {
      type: 'dashboardPanel',
      props: {
        title: 'Fleet pulse',
        subtitle: 'MEANWHILE, ON THE LOT…',
        tone: 'info'
      },
      children: ['metrics']
    },
    metrics: {
      type: 'row',
      props: { className: null },
      children: ['s1', 's2', 's3']
    },
    s1: {
      type: 'dashboardMetric',
      props: { label: 'Nodes', value: '12', detail: 'illustrative', tone: 'success' },
      children: []
    },
    s2: {
      type: 'dashboardMetric',
      props: { label: 'Receipts', value: '48', detail: 'illustrative', tone: 'info' },
      children: []
    },
    s3: {
      type: 'dashboardStatus',
      props: { label: 'Door', status: 'ready', tone: 'success' },
      children: []
    },
    strip: {
      type: 'metricStrip',
      props: { a: 'Alpha 3', b: 'Beta 7', c: 'Gamma 1' },
      children: []
    },
    table: {
      type: 'dashboardTable',
      props: {
        caption: 'Sample services',
        columns: ['service', 'status'],
        rows: [
          ['OSCAL review', 'available'],
          ['Fleet audit', 'not available to you']
        ]
      },
      children: []
    },
    note: {
      type: 'Alert',
      props: {
        title: 'Illustrative',
        message: 'Generated under response_mode=application with the unified pop-art catalog.',
        type: 'info'
      },
      children: []
    }
  }
};

export function seedStubPending() {
  registerPending(stubPendingComposite);
}

export function stubSealedComponents(): SealedComponent[] {
  return popartCatalogComponents as SealedComponent[];
}
