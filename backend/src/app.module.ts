// 功能：应用模块装配与依赖注册。
import { Module } from '@nestjs/common';
import { TypeOrmModule } from '@nestjs/typeorm';
import { DataManager } from './utils/dataManager';

// 导入预约系统的核心逻辑
import { ReservationController } from './reservation.controller';
import { ReservationService } from './reservation.service';

// 导入 4 张表 (注意路径要对，根据你的实际路径调整)
import { ReservationActivity } from './entities/reservation-activity.entity';
import { TimeSlot } from './entities/time-slot.entity';
import { StudentVote } from './entities/student-vote.entity';
import { ReservationRecord } from './entities/reservation-record.entity';
import { ProjectEntity } from './entities/project.entity';
import { LabEntity } from './entities/lab.entity';
import { SessionEntity } from './entities/session.entity';
import { BannerEntity } from './entities/banner.entity';
import { ConfigKVEntity } from './entities/config-kv.entity';
import { CalendarOverrideEntity } from './entities/calendar-override.entity';
import { ClassEntity } from './entities/class.entity';
import { Student } from './entities/student.entity';

import { ProjectsService } from './projects.service';
import { LabsService } from './labs.service';
import { ConfigService } from './config.service';
import { AnnouncementService } from './announcement.service';
import { RenderService } from './render.service';
import { ClassService } from './class.service';
import { DbSeed } from './db.seed';

import { ProjectsController } from './projects.controller';
import { LabsController } from './labs.controller';
import { ConfigController } from './config.controller';
import { AnnouncementController } from './announcement.controller';
import { RenderController } from './render.controller';
import { LabScheduleController } from './lab-schedule.controller';
import { ClassController } from './class.controller';
import { FigureController } from './Figure.controller';

@Module({
  imports: [
    TypeOrmModule.forRootAsync({
      useFactory: () => {
        const dataManager = DataManager.getInstance();
        return {
          type: 'sqlite',
          database: process.env.DB_FILE || dataManager.getDatabasePath(),
          entities: [
            ProjectEntity,
            LabEntity,
            SessionEntity,
            BannerEntity,
            ConfigKVEntity,
            CalendarOverrideEntity,
            ClassEntity
          ],
          // 👇 就是加上这一行！让 NestJS 自动把所有的表登记到总菜单里！ 👇
          autoLoadEntities: true,
          // 开发 true；生产 false
          synchronize: process.env.NODE_ENV !== 'production',
          logging: process.env.TYPEORM_LOGGING === 'true'
        };
      }
    }),
    TypeOrmModule.forFeature([
      // 👇 新增前四个，把表注册给数据库 👇
      ReservationActivity, 
      TimeSlot, 
      StudentVote, 
      ReservationRecord,
      ProjectEntity,
      LabEntity,
      SessionEntity,
      BannerEntity,
      ConfigKVEntity,
      CalendarOverrideEntity,
      ClassEntity,
      Student
    ])
  ],
  controllers: [
    ReservationController,
    ProjectsController,
    LabsController,
    ConfigController,
    AnnouncementController,
    RenderController,
    LabScheduleController,
    ClassController,
    FigureController
  ],
  providers: [
    ReservationService,
    ProjectsService,
    LabsService,
    ConfigService,
    AnnouncementService,
    RenderService,
    ClassService,
    DbSeed
  ]
})
export class AppModule {}
