import { Tabs } from 'expo-router';
export default function Layout() {
  return <Tabs><Tabs.Screen name="index" options={{title:'Customer'}} /><Tabs.Screen name="owner" options={{title:'Owner'}} /><Tabs.Screen name="boutique" options={{title:'Boutique'}} /><Tabs.Screen name="staff" options={{title:'Staff'}} /></Tabs>;
}
