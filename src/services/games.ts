import type { GameAction } from './bindings'
import { gameCover, gameLibrary } from './cmds'
import { mutate } from './mutate'
import { setCacheData, useQuery } from './query-client'

const key = ['game-library'] as const

export function useGames() {
  return useQuery({
    queryKey: key,
    queryFn: () => gameLibrary({ type: 'list' }),
    refetchOnWindowFocus: true,
    refetchInterval: 10000,
  })
}

export function useCover(root: string | null) {
  return useQuery({
    queryKey: ['game-cover', root],
    enabled: !!root,
    queryFn: () => (root ? gameCover(root) : null),
    retry: false,
    refetchOnWindowFocus: false,
  })
}

export function changeGames(action: GameAction) {
  return mutate(() => gameLibrary(action), {
    id: 'game-library',
    onFulfilled: (data) => {
      void setCacheData(key, data)
    },
  })
}
