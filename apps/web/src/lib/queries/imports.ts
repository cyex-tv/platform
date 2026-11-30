// GraphQL operations: imports. Types come from `npm run codegen` (src/lib/gql).
import { graphql } from '../gql';

// Bringing your own emotes in from 7TV, BTTV and FFZ (ADR 0043).

export const IMPORT_JOB_FIELDS = graphql(`
  fragment ImportJobFields on ImportJob {
    id
    provider
    state
    total
    done
    imported
    skipped
    failed
    error
    createdAt
    finishedAt
    items {
      externalId
      name
      outcome
      reason
      emoteId
    }
  }
`);

export const IMPORT_SOURCES = graphql(`
  query ImportSources {
    importSources {
      provider
      name
      available
      reason
      message
      importable
      alreadyImported
      note
      runningJobId
    }
  }
`);

export const IMPORT_PREVIEW = graphql(`
  query ImportPreview($provider: ImportProvider!) {
    importPreview(provider: $provider) {
      provider
      note
      maxPerImport
      emotes {
        externalId
        name
        tags
        animated
        width
        height
        originListing
        originPersonal
        publicListing
        personalUse
        personalReason
        private
        zeroWidth
        notes
        previewUrl
        alreadyImported
        emoteId
        checked
      }
    }
  }
`);

export const START_IMPORT = graphql(`
  mutation StartImport($input: StartImportInput!) {
    startImport(input: $input) {
      ...ImportJobFields
    }
  }
`);

export const IMPORT_JOB = graphql(`
  query ImportJob($id: String!) {
    importJob(id: $id) {
      ...ImportJobFields
    }
  }
`);

// The sign-up prompt shows once: read whether it was dismissed, and dismiss it.
export const IMPORT_PROMPT_SEEN = graphql(`
  query ImportPromptSeen {
    me {
      id
      importPromptSeen
    }
  }
`);

export const DISMISS_IMPORT_PROMPT = graphql(`
  mutation DismissImportPrompt {
    dismissImportPrompt
  }
`);
