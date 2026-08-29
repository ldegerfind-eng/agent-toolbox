import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import ManagedSkillsPanel from '../components/ManagedSkillsPanel'
import { SkillWorkspaceBrowser } from '../components/workspace/SkillWorkspaceBrowser'

export default function SkillsPage() {
  return (
    <Tabs defaultValue="workspace" className="h-full gap-0">
      <div className="border-b border-border px-6 py-3">
        <TabsList>
          <TabsTrigger value="workspace">工作区</TabsTrigger>
          <TabsTrigger value="managed">已管理</TabsTrigger>
        </TabsList>
      </div>
      <TabsContent value="workspace" className="min-h-0">
        <SkillWorkspaceBrowser />
      </TabsContent>
      <TabsContent value="managed" className="min-h-0">
        <ManagedSkillsPanel />
      </TabsContent>
    </Tabs>
  )
}
