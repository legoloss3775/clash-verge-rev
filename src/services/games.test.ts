import { beforeEach, expect, it, vi } from 'vitest'

import { gameLibrary } from './cmds'
import { changeGames } from './games'
import { setCacheData } from './query-client'

vi.mock('./cmds', () => ({ gameLibrary: vi.fn() }))
vi.mock('./notice-service', () => ({ showNotice: { error: vi.fn() } }))
vi.mock('./query-client', () => ({ setCacheData: vi.fn() }))

beforeEach(() => vi.clearAllMocks())

it('publishes the library returned by Clash only after a successful change', async () => {
  const snapshot = { games: [], prompts: false }
  vi.mocked(gameLibrary).mockResolvedValue(snapshot)
  await changeGames({ type: 'prompts', enabled: false })
  expect(gameLibrary).toHaveBeenCalledWith({ type: 'prompts', enabled: false })
  expect(setCacheData).toHaveBeenCalledWith(['game-library'], snapshot)
})

it('does not display a rejected exclusion as active', async () => {
  vi.mocked(gameLibrary).mockRejectedValue(
    new Error('Invalid runtime configuration'),
  )
  await expect(
    changeGames({ type: 'select', path: 'C:\\Games\\Rally.exe', direct: true }),
  ).rejects.toThrow('Invalid runtime configuration')
  expect(setCacheData).not.toHaveBeenCalled()
})
